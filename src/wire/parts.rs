//! One physical route and a fixed list of read-only JLR candidate identifiers.
//! Targets and requests are never accepted as bytes from the operator.
use super::{
    Link, Mode, Pipe, SurveyControl,
    jlr::Read,
    survey::{Route, plan},
};
use crate::{VehicleCapture, analyze, identify};
use std::fmt::Write;
use std::sync::Arc;

const IDS: [u16; 6] = [0xf111, 0xf191, 0xf112, 0xf113, 0xf188, 0xf124];
const INVALID: &str =
    "Select a clean diagnostic recording with one matching VIN reply from the module.";
pub(crate) struct Request {
    route: Route,
    vin: String,
    year: u16,
}
pub(super) fn plan_read(log: &str, source: &str) -> Result<Request, String> {
    if log.len() > 8 * 1024 * 1024 || source.len() > 16 {
        return Err(INVALID.into());
    }
    let a = analyze(log.into());
    if a.truncated
        || a.skipped != 0
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.scan_outcome
            .as_ref()
            .is_some_and(|s| s.incomplete || s.cleanup_uncertain)
        || a.module_parts.iter().any(|p| p.conflict)
    {
        return Err(INVALID.into());
    }
    let [vin] = a.vins.as_slice() else {
        return Err(INVALID.into());
    };
    let year = identify(vin.clone()).ok_or(INVALID)?.year;
    let route = plan(year)
        .into_iter()
        .find(|r| r.candidate().source == source)
        .ok_or(INVALID)?;
    let mut replies = a
        .packets
        .iter()
        .filter(|p| p.source == source)
        .filter_map(|p| p.bytes.strip_prefix(&[0x62, 0xf1, 0x90]));
    if replies.next() != Some(vin.as_bytes()) || replies.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(Request {
        route,
        vin: vin.clone(),
        year,
    })
}

#[uniffi::export]
pub fn module_review(log: String, source: String) -> String {
    let Ok(r) = plan_read(&log, &source) else {
        return String::new();
    };
    let route = r.route.candidate();
    let ids = IDS.map(|id| format!("{id:04X}")).join(", ");
    format!(
        "Isolated bench only · {} candidate · {} → {}\n{} · VIN ending {}\nRead VIN (22 F1 90). After an exact match, read hardware, assembly, strategy and calibration candidates using service 22 ({ids}). May wake the module. Records the VIN. Hardware and ECU support unverified.",
        route.module,
        route.request_id,
        source,
        r.year,
        &r.vin[11..]
    )
}

#[uniffi::export]
pub fn module_capture(
    log: String,
    source: String,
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
    let request = match plan_read(&log, &source) {
        Ok(r) => r,
        Err(e) => return reject(e),
    };
    let year = request.year;
    let mut result = crate::mongoose::capture(Mode::Parts(request, control), serial);
    result.log = crate::annotate_scan(result.log, result.note.clone(), "parts".into(), year);
    result
}

impl<T: Pipe> Link<'_, T> {
    fn part_reply(
        &mut self,
        route: Route,
        control: &SurveyControl,
        read: Read,
    ) -> Result<Option<Vec<u8>>, String> {
        control.check()?;
        self.power()?;
        control.check()?;
        if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
            return Err("Unexpected data before module request".into());
        }
        let reply = self.read_module(route.bus, route.target, read)?;
        self.quiet_after_read()?;
        control.check()?;
        if reply.is_none()
            && !(matches!(read, Read::Part(_)) && self.inbox.last_negative == Some(0x31))
        {
            return Err("Missing or negative response during module identification".into());
        }
        Ok(reply)
    }

    pub(super) fn read_parts(&mut self, r: Request, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        let Route {
            bus,
            target,
            module,
        } = r.route;
        self.start_raw(bus, false)?;
        self.add_filter(bus.channel(), &bus.filter(Some(target)))?;
        self.inbox.rx = Some(target.1);
        let id = self
            .part_reply(r.route, control, Read::Vin)?
            .ok_or("Missing module VIN")?;
        if &id[3..] != r.vin.as_bytes() {
            return Err("VIN differs from the selected scan. Parts withheld.".into());
        }
        for did in IDS {
            let reply = self.part_reply(r.route, control, Read::Part(did))?;
            if let Some(data) = reply {
                writeln!(
                    self.journal,
                    "{module} candidate · {did:04X} · {} bytes",
                    data.len() - 3
                )
                .unwrap();
            } else {
                writeln!(
                    self.journal,
                    "{module} candidate · {did:04X} · NRC 31, request out of range"
                )
                .unwrap();
            }
        }
        self.inbox.rx = None;
        self.remove_filter(bus.channel())
    }
}
