//! One selected UDS fault, one compiled route. Never accept a raw target,
//! data identifier, record number or diagnostic payload from a caller.
use super::{
    Link, Mode, Pipe, SurveyControl,
    jlr::Read,
    survey::{Route, plan},
};
use crate::{VehicleCapture, analyze, identify};
use std::fmt::Write;
use std::sync::Arc;

pub(crate) struct Request {
    route: Route,
    vin: String,
    year: u16,
    dtc: [u8; 3],
}
const LIMIT: usize = 4;
const REFERENCE: &str =
    "Select one UDS fault from a complete scan with a VIN from that same module.";

// Select the original bytes from the received record. Never derive a
// request by parsing text into a DTC or trusting a row number in the UI.
fn selected(data: &[u8], code: &str) -> Result<[u8; 3], String> {
    let [0x59, 2, mask, records @ ..] = data else {
        return Err(REFERENCE.into());
    };
    let mut matched = None;
    for row in records.chunks_exact(4) {
        if format!("{}-{:02X}", crate::capture::dtc(row), row[2]) != code {
            continue;
        }
        if matched.is_some() || row[3] & mask & 0xaf == 0 || row[..3] == [0, 0, 0] {
            return Err("Duplicate or unsupported fault status. Snapshot withheld.".into());
        }
        matched = Some([row[0], row[1], row[2]]);
    }
    matched.ok_or_else(|| "Selected fault and suffix absent from this module.".into())
}

pub(super) fn plan_read(log: &str, source: &str, code: &str) -> Result<Request, String> {
    if log.len() > 8 * 1024 * 1024 || source.len() > 16 || code.len() != 8 {
        return Err(REFERENCE.into());
    }
    let a = analyze(log.into());
    if a.truncated
        || a.vin_search.as_ref().is_some_and(|r| r.profile.is_none())
        || a.skipped != 0
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.scan_outcome
            .as_ref()
            .is_some_and(|s| s.cleanup_uncertain || s.incomplete)
    {
        return Err(REFERENCE.into());
    }
    let [vin] = a.vins.as_slice() else {
        return Err(REFERENCE.into());
    };
    let profile = identify(vin.clone()).ok_or(REFERENCE)?;
    let route = plan(profile.year)
        .into_iter()
        .find(|r| r.candidate().source == source)
        .ok_or(REFERENCE)?;
    let mut seen = false;
    let mut dtc = None;
    for p in a.packets.iter().filter(|p| p.source == source) {
        match p.bytes.as_slice() {
            [0x62, 0xf1, 0x90, bytes @ ..] if !seen && bytes == vin.as_bytes() => seen = true,
            [0x59, 2, ..] if seen && dtc.is_none() => dtc = Some(selected(&p.bytes, code)?),
            [0x62, 0xf1, 0x90, ..] | [0x59, 2, ..] => return Err(REFERENCE.into()),
            _ => {}
        }
    }
    Ok(Request {
        route,
        vin: vin.clone(),
        year: profile.year,
        dtc: dtc.ok_or(REFERENCE)?,
    })
}

#[uniffi::export]
pub fn snapshot_review(log: String, source: String, code: String) -> String {
    let Ok(r) = plan_read(&log, &source, &code) else {
        return String::new();
    };
    let c = r.route.candidate();
    format!(
        "Isolated bench only · {} candidate · {} → {}\n{} · {} · VIN ending {}\nRead VIN (22 F1 90), current faults (19 02 AF) and snapshot index (19 03). Only an exact VIN and fault match allows up to {LIMIT} listed records (19 04). May wake the module. Replaces the session and records the VIN. Hardware and ECU support unverified.",
        c.module,
        c.request_id,
        c.source,
        r.year,
        code,
        &r.vin[11..]
    )
}

#[uniffi::export]
pub fn snapshot_capture(
    log: String,
    source: String,
    code: String,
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
    if let Err(e) = control.check() {
        return reject(e);
    }
    let request = match plan_read(&log, &source, &code) {
        Ok(r) => r,
        Err(e) => return reject(e),
    };
    let year = request.year;
    let mut result = crate::mongoose::capture(Mode::Snapshot(request, control), serial);
    result.log = crate::annotate_scan(result.log, result.note.clone(), "snapshot".into(), year);
    result
}

impl<T: Pipe> Link<'_, T> {
    fn snapshot_reply(
        &mut self,
        r: &Request,
        control: &SurveyControl,
        read: Read,
    ) -> Result<Vec<u8>, String> {
        control.check()?;
        self.power()?;
        control.check()?;
        if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
            return Err("Unexpected data before snapshot request".into());
        }
        let bytes = self
            .read_module(r.route.bus, r.route.target, read)?
            .ok_or("Missing or negative response during snapshot read")?;
        self.quiet_after_read()?;
        control.check()?;
        Ok(bytes)
    }

    pub(super) fn snapshot(&mut self, r: Request, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        let Route {
            bus,
            target,
            module,
        } = r.route;
        self.start_raw(bus, false)?;
        self.add_filter(bus.channel(), &bus.filter(Some(target)))?;
        self.inbox.rx = Some(target.1);
        let id = self.snapshot_reply(&r, control, Read::Vin)?;
        if &id[3..] != r.vin.as_bytes() {
            return Err("VIN differs from the selected scan. Snapshot withheld.".into());
        }
        let faults = self.snapshot_reply(&r, control, Read::Faults)?;
        let code = format!("{}-{:02X}", crate::capture::dtc(&r.dtc), r.dtc[2]);
        if selected(&faults, &code)? != r.dtc {
            return Err("Fault bytes changed. Snapshot withheld.".into());
        }
        let index = self.snapshot_reply(&r, control, Read::SnapshotIndex)?;
        let mut records = Vec::new();
        for row in index[2..].chunks_exact(4).filter(|row| row[..3] == r.dtc) {
            let number = row[3];
            if number == 0xff || records.contains(&number) || records.len() >= LIMIT {
                return Err("Ambiguous or oversized snapshot index. No record requested.".into());
            }
            records.push(number);
        }
        writeln!(
            self.journal,
            "{module} candidate · {code} · {} matching snapshot records listed",
            records.len()
        )
        .unwrap();
        for number in records {
            let reply = self.snapshot_reply(&r, control, Read::Snapshot(r.dtc, number))?;
            if reply[6] != number || reply[7] == 0 || reply.len() < 8 + 3 * usize::from(reply[7]) {
                return Err("Wrong snapshot number or invalid identifier count".into());
            }
            writeln!(
                self.journal,
                "{code} · snapshot {number:02X} · {} identifiers reported",
                reply[7]
            )
            .unwrap();
        }
        self.inbox.rx = None;
        self.remove_filter(bus.channel())
    }
}
