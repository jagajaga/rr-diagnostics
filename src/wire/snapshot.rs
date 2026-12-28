//! One selected UDS fault, one compiled route. Never accept a raw target,
//! data identifier, record number or diagnostic payload from a caller.
use super::{Link, Mode, Pipe, SurveyControl, jlr::Read, targeted};
use crate::{VehicleCapture, capture::archive::valid_faults};
use std::{fmt::Write, sync::Arc};

pub(crate) struct Request {
    target: targeted::Request,
    dtc: [u8; 3],
}

const LIMIT: usize = 4;
const INVALID: &str =
    "Select a fault and suffix from one complete module scan with a matching VIN.";

pub(super) fn plan_read(log: &str, source: &str, code: &str) -> Result<Request, String> {
    if log.len() > 8 * 1024 * 1024 || source.len() > 16 || code.len() != 8 {
        return Err(INVALID.into());
    }
    let a = crate::analyze(log.into());
    let target = targeted::from_analysis(&a, source)?;
    let rechecked = a
        .snapshot_coverage
        .iter()
        .any(|c| c.source == source && c.verified)
        || a.extended_records
            .iter()
            .any(|r| r.source == source && r.matched);
    // A partial sequence must not be used as if it were the initial scan.
    if a.extended_records
        .iter()
        .any(|r| r.source == source && !r.matched)
        || a.snapshot_coverage.iter().any(|c| {
            c.source == source
                && !c.verified
                && a.scan_outcome
                    .as_ref()
                    .is_some_and(|s| s.operation == "archive")
        })
    {
        return Err(INVALID.into());
    }
    let mut vin = false;
    let mut list = None;
    let mut repeated = false;
    for p in a.packets.iter().filter(|p| p.source == source) {
        match p.bytes.as_slice() {
            [0x62, 0xf1, 0x90, ..] => vin = true,
            [0x59, 2, ..] if vin && list.is_none() && valid_faults(&p.bytes) => {
                list = Some(p.bytes.as_slice())
            }
            [0x59, 2, ..] if rechecked && !repeated && list == Some(p.bytes.as_slice()) => {
                repeated = true
            }
            [0x59, 2, ..] => return Err(INVALID.into()),
            _ => {}
        }
    }
    // Never parse an arbitrary user-supplied DTC into request bytes.
    let row = list.ok_or(INVALID)?[3..]
        .chunks_exact(4)
        .find(|row| format!("{}-{:02X}", crate::capture::dtc(row), row[2]) == code)
        .ok_or(INVALID)?;
    Ok(Request {
        target,
        dtc: [row[0], row[1], row[2]],
    })
}

#[uniffi::export]
pub fn snapshot_review(log: String, source: String, code: String) -> String {
    let Ok(r) = plan_read(&log, &source, &code) else {
        return String::new();
    };
    let c = r.target.route.candidate();
    format!(
        "Isolated bench only · {} candidate · {} → {}\n{} · {} · VIN ending {}\nRead VIN (22 F1 90), current faults (19 02 AF) and snapshot index (19 03). Only an exact VIN and fault match allows up to {LIMIT} listed records (19 04). May wake the module. Replaces the session and records the VIN. Hardware and ECU support unverified.",
        c.module,
        c.request_id,
        c.source,
        r.target.year,
        code,
        &r.target.vin[11..]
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
    capture(
        log,
        source,
        code,
        serial,
        confirmed,
        control,
        Kind::Snapshot,
    )
}

#[uniffi::export]
pub fn extended_review(log: String, source: String, code: String) -> String {
    let Ok(r) = plan_read(&log, &source, &code) else {
        return String::new();
    };
    let c = r.target.route.candidate();
    let [a, b, d] = r.dtc;
    format!(
        "Isolated bench only · {} candidate · {} → {}\n{} · {} · VIN ending {}\nConfirm VIN (22 F1 90) and faults (19 02 AF), request all extended records for this code only (19 06 {a:02X} {b:02X} {d:02X} FF), then recheck faults. May wake the module. Replaces the session and records the VIN. Hardware, support and counter meanings are unverified.",
        c.module,
        c.request_id,
        source,
        r.target.year,
        code,
        &r.target.vin[11..]
    )
}

#[uniffi::export]
pub fn extended_capture(
    log: String,
    source: String,
    code: String,
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
) -> VehicleCapture {
    capture(
        log,
        source,
        code,
        serial,
        confirmed,
        control,
        Kind::Extended,
    )
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Snapshot,
    Extended,
}

fn capture(
    log: String,
    source: String,
    code: String,
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
    kind: Kind,
) -> VehicleCapture {
    let reject = |note| VehicleCapture {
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
    let year = request.target.year;
    let operation = match kind {
        Kind::Snapshot => "snapshot",
        Kind::Extended => "extended",
    };
    let mut result = crate::mongoose::capture(Mode::Fault(request, control, kind), serial);
    result.log = crate::annotate_scan(result.log, result.note.clone(), operation.into(), year);
    result
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn read_fault(
        &mut self,
        r: Request,
        control: &SurveyControl,
        kind: Kind,
    ) -> Result<(), String> {
        self.open_target(&r.target, control)?;
        let route = r.target.route;
        let mut read = |kind| {
            self.target_reply(route, control, kind, None)?
                .ok_or_else(|| String::from("Missing fault response"))
        };
        let faults = read(Read::Faults)?;
        if !valid_faults(&faults) {
            return Err("Ambiguous fault list. Further reads withheld.".into());
        }
        let row = faults[3..]
            .chunks_exact(4)
            .find(|row| row[..3] == r.dtc)
            .ok_or("Selected fault or suffix missing. Further reads withheld.")?;
        let code = format!("{}-{:02X}", crate::capture::dtc(row), row[2]);
        let module = route.module;
        match kind {
            Kind::Extended => {
                let response = read(Read::Extended([row[0], row[1], row[2], row[3]]))?;
                if read(Read::Faults)? != faults {
                    return Err("Fault list changed during extended record read.".into());
                }
                writeln!(self.journal,"{module} candidate · {code} · {} extended data bytes · fault list repeated unchanged",response.len()-6).unwrap();
            }
            Kind::Snapshot => self.read_snapshots(&r, control, &code)?,
        }
        self.inbox.rx = None;
        self.remove_filter(route.bus.channel())
    }

    fn read_snapshots(
        &mut self,
        r: &Request,
        control: &SurveyControl,
        code: &str,
    ) -> Result<(), String> {
        let module = r.target.route.module;
        let index = self
            .target_reply(r.target.route, control, Read::SnapshotIndex, None)?
            .ok_or("Missing snapshot index")?;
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
            let reply = self
                .target_reply(r.target.route, control, Read::Snapshot(r.dtc, number), None)?
                .ok_or("Missing snapshot record")?;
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
        Ok(())
    }
}
