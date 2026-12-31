//! VIN and response checks shared by the module-level reads.
use super::{
    Link, Mode, Pipe, SurveyControl,
    jlr::Read,
    survey::{Route, plan},
};
use crate::{VehicleCapture, analyze, identify};
use std::{sync::Arc, time::Instant};
const INVALID: &str =
    "Select a clean diagnostic recording with one matching VIN reply from the module.";
pub(crate) struct Request {
    pub(super) route: Route,
    pub(crate) vin: String,
    pub(super) year: u16,
}
pub(crate) fn plan_read(log: &str, source: &str) -> Result<Request, String> {
    if log.len() > 8 * 1024 * 1024 || source.len() > 16 {
        return Err(INVALID.into());
    }
    from_analysis(&analyze(log.into()), source)
}

pub(super) fn from_analysis(a: &crate::Analysis, source: &str) -> Result<Request, String> {
    if a.truncated
        || a.vin_search.as_ref().is_some_and(|r| r.profile.is_none())
        || a.skipped != 0
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.scan_outcome.as_ref().is_some_and(|s| {
            s.incomplete
                || s.cleanup_uncertain
                || (s.operation == "address" && a.address_results.is_empty())
        })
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

pub(super) fn run(
    log: String,
    source: String,
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
    archive: bool,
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
    let (mode, name) = if archive {
        (Mode::Archive(request, control), "archive")
    } else {
        (Mode::Parts(request, control), "parts")
    };
    let mut result = crate::mongoose::capture(mode, serial);
    result.log = crate::annotate_scan(result.log, result.note.clone(), name.into(), year);
    result
}
impl<T: Pipe> Link<'_, T> {
    pub(super) fn checked_query(
        &mut self,
        route: Route,
        control: &SurveyControl,
        read: Read,
        until: Option<Instant>,
    ) -> Result<Option<Vec<u8>>, String> {
        control.check()?;
        self.power()?;
        control.check()?;
        if until.is_some_and(|end| Instant::now() >= end) {
            return Err("Module read time limit reached".into());
        }
        let reply = self.read_module(route.bus, route.target, read)?;
        control.check()?;
        Ok(reply)
    }

    pub(super) fn target_reply(
        &mut self,
        route: Route,
        control: &SurveyControl,
        read: Read,
        until: Option<Instant>,
    ) -> Result<Option<Vec<u8>>, String> {
        let reply = self.checked_query(route, control, read, until)?;
        if reply.is_none()
            && !(matches!(read, Read::Part(_)) && self.inbox.last_negative == Some(0x31))
        {
            return Err("Missing or negative response during module read".into());
        }
        Ok(reply)
    }

    pub(super) fn open_target(
        &mut self,
        r: &Request,
        control: &SurveyControl,
    ) -> Result<(), String> {
        control.check()?;
        let Route { bus, target, .. } = r.route;
        self.start_raw(bus, false)?;
        self.add_filter(bus.channel(), &bus.filter(Some(target)))?;
        self.inbox.rx = Some(target.1);
        let id = self
            .target_reply(r.route, control, Read::Vin, None)?
            .ok_or("Missing module VIN")?;
        if &id[3..] != r.vin.as_bytes() {
            return Err("VIN differs from the selected scan. Further reads withheld.".into());
        }
        Ok(())
    }
}
