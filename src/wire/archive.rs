//! A single confirmed read-only collection. No clearing, session changes
//! or wildcard requests. The index is read from the selected ECU directly.
pub(super) use super::targeted::plan_read;
use super::{
    Link, Pipe, SurveyControl,
    jlr::Read,
    targeted::{self, Request},
};
use crate::{
    VehicleCapture,
    capture::archive::{MAX_RECORDS, index, record_key, valid_faults},
};
use std::{fmt::Write, sync::Arc};

#[uniffi::export]
pub fn archive_review(log: String, source: String) -> String {
    let Ok(r) = plan_read(&log, &source) else {
        return String::new();
    };
    let c = r.route.candidate();
    format!(
        "Isolated bench only · {} candidate · {} → {}\n{} · VIN ending {}\nConfirm VIN (22 F1 90), read faults (19 02 AF), the snapshot index (19 03) and up to {MAX_RECORDS} listed records (19 04), including codes outside the fault list. Recheck the index and faults. May wake the module. Records the VIN. No fault clearing. Hardware and ECU support unverified.",
        c.module,
        c.request_id,
        source,
        r.year,
        &r.vin[11..]
    )
}

#[uniffi::export]
pub fn archive_capture(
    log: String,
    source: String,
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
) -> VehicleCapture {
    targeted::run(log, source, serial, confirmed, control, true)
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn read_archive(
        &mut self,
        r: Request,
        control: &SurveyControl,
    ) -> Result<(), String> {
        self.open_target(&r, control)?;
        let route = r.route;
        let mut read = |kind| {
            self.target_reply(route, control, kind)?
                .ok_or_else(|| String::from("Missing archive response"))
        };
        let faults = read(Read::Faults)?;
        if !valid_faults(&faults) {
            return Err("Ambiguous fault list".into());
        }
        let first = read(Read::SnapshotIndex)?;
        let keys = index(&first)?;
        for &[a, b, c, n] in &keys {
            let reply = read(Read::Snapshot([a, b, c], n))?;
            if record_key(&reply) != Some([a, b, c, n]) {
                return Err("Snapshot record or identifier count disagrees with request".into());
            }
        }
        if read(Read::SnapshotIndex)? != first {
            return Err("Snapshot index changed during collection".into());
        }
        if read(Read::Faults)? != faults {
            return Err("Fault list changed during collection".into());
        }
        writeln!(
            self.journal,
            "{} candidate · {} indexed snapshots · fault list and index repeated unchanged",
            route.module,
            keys.len()
        )
        .unwrap();
        self.inbox.rx = None;
        self.remove_filter(route.bus.channel())
    }
}
