//! VIN-only search before the year and engine are known. Shared with the
//! single-network reader so the approved address lists cannot drift apart.
use super::{
    Bus, CandidateRoute, Link, Mode, Pipe, SurveyControl,
    jlr::{Read, Target},
    survey::Route,
};
use crate::{Analysis, Profile, VehicleCapture};
use std::fmt::Write;
use std::sync::Arc;
use std::sync::atomic::Ordering;

const fn route(bus: Bus, module: &'static str, target: Target) -> Route {
    Route {
        bus,
        module,
        target,
    }
}

// SDD search order as transcribed in jlr-scanner's car_number_addresses.json.
// Cross-programme candidates only. Never infer equipment from these names.
pub(super) const SEARCH: [Route; 10] = [
    route(Bus::Hs11, "PBM", Target(0x7b4, 0x7bc)),
    route(Bus::Hs11, "PBM", Target(0x756, 0x75e)),
    route(Bus::Hs11, "BCM", Target(0x726, 0x72e)),
    route(Bus::Ms11, "BCM", Target(0x726, 0x72e)),
    route(Bus::Hs11, "PCM", Target(0x7e0, 0x7e8)),
    route(Bus::Hs29, "PBM", Target::fixed(0x2a)),
    route(Bus::Ms29, "BCM", Target::fixed(0x52)),
    route(Bus::Hs29, "PCM", Target::fixed(0x10)),
    route(Bus::Ms29, "ACM", Target::fixed(0x80)),
    route(Bus::Ms29, "GWM", Target::fixed(0xd8)),
];

#[uniffi::export]
pub fn vin_search_routes() -> Vec<CandidateRoute> {
    SEARCH.iter().map(|r| r.candidate()).collect()
}

#[uniffi::export]
pub fn vehicle_search(
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
) -> VehicleCapture {
    let reject = |note: String| VehicleCapture {
        note,
        log: String::new(),
    };
    if !confirmed {
        return reject("Explicit operator confirmation required".into());
    }
    if let Err(note) = control.check() {
        return reject(note);
    }
    let mut result = crate::mongoose::capture(Mode::VinSearch(control.clone()), serial);
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}

fn classify(reply: &[u8], bus: Bus) -> Result<Profile, &'static str> {
    let bytes = reply
        .strip_prefix(&[0x62, 0xf1, 0x90])
        .ok_or("Expected a VIN reply")?;
    if bytes.len() != 17
        || !bytes
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
    {
        return Err("Invalid VIN characters");
    }
    let vin = std::str::from_utf8(bytes).map_err(|_| "Invalid VIN bytes")?;
    let profile = crate::identify(vin.to_owned()).ok_or("Unrecognized vehicle or VIN layout")?;
    if profile.year < 2005 || (profile.year < 2010) != bus.extended() {
        return Err("VIN year and CAN addressing do not match the supported groups");
    }
    Ok(profile)
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn find_vehicle(&mut self, control: &SurveyControl) -> Result<(), String> {
        let mut current = None;
        for (i, r) in SEARCH.iter().enumerate() {
            control.check()?;
            if current != Some(r.bus) {
                if let Some(node) = self.channel.take() {
                    self.command(node, 7, &[])
                        .map_err(|e| format!("CAN close failed. Cleanup uncertain · {e}"))?;
                    self.power()?;
                    control.check()?;
                }
                self.start_raw(r.bus, false)?;
                current = Some(r.bus);
            }
            control.step.store((i + 1) as u32, Ordering::Release);
            writeln!(
                self.journal,
                "VIN search {}/{} · {} candidate · {}",
                i + 1,
                SEARCH.len(),
                r.module,
                r.candidate().source
            )
            .unwrap();
            self.power()?;
            control.check()?;
            self.add_filter(r.bus.channel(), &r.bus.filter(Some(r.target)))?;
            self.inbox.rx = Some(r.target.1);
            control.check()?;
            if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
                return Err("Unexpected data before VIN request".into());
            }
            let response = self.read_module(r.bus, r.target, Read::Vin)?;
            self.quiet_after_read()?;
            control.check()?;
            self.inbox.rx = None;
            self.remove_filter(r.bus.channel())
                .map_err(|e| format!("Filter removal failed. Cleanup uncertain · {e}"))?;
            control.check()?;
            if let Some(data) = response {
                let profile = classify(&data, r.bus)?;
                writeln!(
                    self.journal,
                    "L322 candidate · {} {} · no fault requests",
                    profile.year, profile.engine
                )
                .unwrap();
                return Ok(());
            }
            if let Some(nrc) = self.inbox.last_negative
                && nrc != 0x31
            {
                return Err(format!("VIN search stopped on negative response {nrc:02X}"));
            }
        }
        Err("No VIN returned from the ten candidates".into())
    }
}

/// A missing window count can invalidate the sequence but never supply a VIN.
/// The header is advisory and this check is never permission for another read.
pub(crate) fn match_search(a: &Analysis) -> Result<(Profile, usize), &'static str> {
    let meta = a
        .scan_outcome
        .as_ref()
        .filter(|s| s.operation == "identify")
        .ok_or("Missing identification header")?;
    if a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || a.sequence_gaps != 0
        || meta.incomplete
        || meta.operator_stop
        || meta.cleanup_uncertain
    {
        return Err("Interrupted, damaged or uncertain identification");
    }
    let (last, earlier) = a.packets.split_last().ok_or("No VIN response")?;
    let routes = vin_search_routes();
    let mut next = 0;
    let mut pending = None;
    let mut refused = 0;
    for p in earlier {
        let i = routes
            .iter()
            .position(|r| r.source == p.source)
            .ok_or("Unexpected VIN route")?;
        if i < next || pending.is_some_and(|step| step != i) {
            return Err("VIN response order changed");
        }
        match p.bytes.as_slice() {
            [0x7f, 0x22, 0x78] => pending = Some(i),
            [0x7f, 0x22, 0x31] => {
                refused += 1;
                next = i + 1;
                pending = None;
            }
            _ => return Err("Unexpected reply before final VIN"),
        }
    }
    let index = routes
        .iter()
        .position(|r| r.source == last.source)
        .ok_or("Unknown VIN source")?;
    if index < next
        || pending.is_some_and(|step| step != index)
        || index != refused + usize::from(meta.unanswered_windows)
    {
        return Err("Search order and reported missing windows disagree");
    }
    let profile = classify(&last.bytes, SEARCH[index].bus)?;
    if a.vins.len() != 1 || &last.bytes[3..] != a.vins[0].as_bytes() {
        return Err("No unique matching VIN");
    }
    Ok((profile, index))
}

#[uniffi::export]
pub fn vehicle_match(log: String) -> Option<Profile> {
    if log.len() > 65536 {
        return None;
    }
    crate::analyze(log).vin_search?.profile
}
