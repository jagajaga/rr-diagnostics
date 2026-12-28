//! One physical route and a fixed list of read-only JLR candidate identifiers.
//! Targets and requests are never accepted as bytes from the operator.
use super::{
    Link, Pipe, SurveyControl,
    jlr::Read,
    targeted::{self, Request},
};
use crate::VehicleCapture;
use std::fmt::Write;
use std::sync::Arc;

pub(crate) const IDS: [u16; 6] = [0xf111, 0xf191, 0xf112, 0xf113, 0xf188, 0xf124];
pub(super) use super::targeted::plan_read;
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
    targeted::run(log, source, serial, confirmed, control, false)
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn read_parts(&mut self, r: Request, control: &SurveyControl) -> Result<(), String> {
        self.open_target(&r, control)?;
        self.part_numbers(r.route, control, None)?;
        self.inbox.rx = None;
        self.remove_filter(r.route.bus.channel())
    }

    pub(super) fn part_numbers(
        &mut self,
        route: super::survey::Route,
        control: &SurveyControl,
        until: Option<std::time::Instant>,
    ) -> Result<(), String> {
        let module = route.module;
        for did in IDS {
            let reply = self.target_reply(route, control, Read::Part(did), until)?;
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
        Ok(())
    }
}
