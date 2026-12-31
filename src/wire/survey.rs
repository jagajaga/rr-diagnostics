//! Candidate physical CAN routes. These are never inferred from user traffic.
//! See TECHNICAL.md for the source intersection and omissions for each group.
use super::jlr::{Read, Target};
use super::{Bus, Link, Pipe};
use crate::capture::archive::MAX_INSPECTION_RECORDS;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::{
    fmt::Write,
    time::{Duration, Instant},
};

#[derive(Default, uniffi::Object)]
pub struct SurveyControl {
    stopped: AtomicBool,
    activity: std::sync::Mutex<Vec<String>>,
    pub(super) step: AtomicU32,
    // Zero closes the marker gate. Otherwise this is the next marker number.
    display_next: AtomicU32,
}
#[uniffi::export]
impl SurveyControl {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release)
    }
    /// Mark an observed display change locally. Returns 1..32 during a dashboard
    /// recording or zero if closed, stopped or full. A mark precedes the next
    /// frame processed by the host. USB buffering and human reaction time apply.
    /// A mark at the end may have no following frame.
    pub fn mark_display(&self) -> u32 {
        if self.stopped.load(Ordering::Acquire) {
            return 0;
        }
        self.display_next
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (1..=32).contains(&n).then(|| n + 1)
            })
            .unwrap_or(0)
    }
    /// Current route and completed outcomes, never raw packets or VIN bytes.
    pub fn recent_routes(&self) -> Vec<String> {
        self.activity
            .lock()
            .unwrap()
            .iter()
            .rev()
            .take(3)
            .cloned()
            .collect()
    }
    pub fn progress(&self) -> u32 {
        self.step.load(Ordering::Acquire)
    }
}
impl SurveyControl {
    pub(super) fn begin_display(&self) {
        self.display_next.store(1, Ordering::Release);
    }
    pub(super) fn flush_display(&self, log: &mut String, next: &mut u32, close: bool) {
        let until = if close {
            self.display_next.swap(0, Ordering::AcqRel)
        } else {
            self.display_next.load(Ordering::Acquire)
        };
        while *next < until {
            writeln!(log, "# display-mark {next}").unwrap();
            *next += 1;
        }
    }
    pub(super) fn activity(&self, line: String) {
        self.activity.lock().unwrap().push(line);
    }
    pub(super) fn report(&self, index: usize, route: Route, detail: &str) {
        let line = format!(
            "{} · {} {:X} · {detail}",
            route.module,
            if route.bus.medium() { "MS" } else { "HS" },
            route.target.0
        );
        let mut lines = self.activity.lock().unwrap();
        lines.truncate(index);
        lines.push(line);
    }
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.stopped.load(Ordering::Acquire) {
            Err("Stopped by operator".into())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Route {
    pub(super) bus: Bus,
    pub(super) target: Target,
    pub(super) module: &'static str,
}

pub(super) fn plan(year: u16) -> Vec<Route> {
    // JLR CANLinkMonitorData + LM bus membership. MY07 addresses are one byte.
    // MY10 IDs in this subset have a separate request/response pair.
    let (hs, ms): (&[(u16, &str)], &[(u16, &str)]) = match year {
        2007..=2009 => (
            &[
                (0x2a, "PBM"),
                (0x10, "PCM"),
                (0x18, "TCM"),
                (0x19, "TCCM"),
                (0x1a, "RDCM"),
                (0x1c, "ATCM"),
                (0x20, "VDM"),
                (0x2b, "RLM"),
                (0x32, "SASM"),
                (0x58, "RCM"),
                (0x5a, "OCS"),
                (0x60, "IPC"),
                (0x70, "FLM"),
            ],
            &[
                (0x80, "ACM"),
                (0x6d, "RDUM"),
                (0x99, "RHVAC"),
                (0x9c, "DCSM"),
                (0xba, "RBM"),
                (0xc0, "VIM"),
                (0xda, "TPM"),
            ],
        ),
        2010..=2012 => (
            &[
                (0x756, "PBM"),
                (0x7e0, "PCM"),
                (0x720, "IPC"),
                (0x737, "RCM"),
                (0x760, "ABS"),
                (0x761, "TCCM"),
                (0x765, "OCS"),
                (0x792, "ATCM"),
                (0x795, "RDCM"),
                (0x7d3, "RLM"),
                (0x7e1, "TCM"),
            ],
            &[
                (0x727, "ACM"),
                (0x705, "RDUM"),
                (0x766, "RBM"),
                (0x776, "DCSM"),
                (0x785, "RHVAC"),
            ],
        ),
        _ => return vec![],
    };
    let buses = if year < 2010 {
        [Bus::Hs29, Bus::Ms29]
    } else {
        [Bus::Hs11, Bus::Ms11]
    };
    [hs, ms]
        .into_iter()
        .zip(buses)
        .flat_map(|(entries, bus)| {
            entries.iter().map(move |&(addr, module)| {
                let target = if bus.extended() {
                    Target::fixed(u8::try_from(addr).expect("fixed physical address"))
                } else {
                    Target(addr.into(), u32::from(addr) + 8)
                };
                Route {
                    bus,
                    target,
                    module,
                }
            })
        })
        .collect()
}

#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct CandidateRoute {
    pub module: String,
    pub source: String,
    pub request_id: String,
}

impl Route {
    pub(super) fn candidate(self) -> CandidateRoute {
        let name = if self.bus.medium() { "ms0" } else { "hs0" };
        CandidateRoute {
            module: self.module.into(),
            source: format!("{name} {:X}", self.target.1),
            request_id: format!("{:X}", self.target.0),
        }
    }
}

#[uniffi::export]
pub fn survey_routes(year: u16) -> Vec<CandidateRoute> {
    plan(year).into_iter().map(Route::candidate).collect()
}

pub(super) fn no_reply(service: &str, negative: Option<u8>) -> String {
    match negative {
        Some(0x21) => format!("{service} · Busy (21)"),
        Some(nrc) => format!("{service} · Refused ({nrc:02X})"),
        None => format!("{service} · No reply"),
    }
}

#[derive(PartialEq)]
pub(super) enum Scan {
    Quick,
    Inspection,
    Media,
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn survey(
        &mut self,
        year: u16,
        engine: &str,
        control: &SurveyControl,
        scan: Scan,
    ) -> Result<(), String> {
        // On the 2008 diesel the opening pair can be busy or silent while
        // RLM, IPC and ACM supply a consistent VIN. Only the quick survey
        // continues VIN discovery. Never request faults by address here.
        let extended_search = scan == Scan::Quick && year == 2008 && engine == "3.6 TDV8";
        let inspection = scan == Scan::Inspection;
        let media = scan == Scan::Media;
        let until = match scan {
            Scan::Quick => None,
            Scan::Inspection => Some(Instant::now() + Duration::from_secs(180)),
            Scan::Media => Some(Instant::now() + Duration::from_secs(90)),
        };
        let mut remaining = MAX_INSPECTION_RECORDS;
        let routes = if media {
            super::media::media_plan(year)
        } else {
            plan(year)
        };
        if routes.is_empty() {
            return Err("No CAN survey for this model year".into());
        }
        let mut identity: Option<String> = None;
        let mut matched = 0;
        let mut answered = 0;
        let mut records = 0;
        let mut current = None;
        writeln!(
            self.journal,
            "\n{year} · {} candidate routes · module names unverified",
            routes.len()
        )
        .unwrap();
        if inspection {
            writeln!(self.journal, "Detailed inspection · up to {MAX_INSPECTION_RECORDS} snapshots in total · six part identifiers per eligible module").unwrap();
        }
        if media {
            writeln!(
                self.journal,
                "Media scan · MS-CAN via ACM · optical ring status unknown"
            )
            .unwrap();
        }
        for (i, &route) in routes.iter().enumerate() {
            control.check()?;

            if until.is_some_and(|end| Instant::now() >= end) {
                return Err("Inspection time limit reached".into());
            }
            let Route {
                bus,
                target,
                module,
            } = route;
            if !media && !extended_search && i == 2 && identity.is_none() {
                return Err(
                    "No matching VIN from parking brake or powertrain. Remaining routes skipped."
                        .into(),
                );
            }
            control.report(i, route, "Checking VIN · 22 F190");
            control.step.store(i as u32 + 1, Ordering::Release);
            if current != Some(bus) {
                if let Some(node) = self.channel.take() {
                    self.command(node, 7, &[]).map_err(|e| {
                        format!("HS close failed · {e}. MS skipped. Cleanup uncertain.")
                    })?;
                    self.power()?;
                }
                self.start_raw(bus, false)?;
                current = Some(bus);
            }
            writeln!(
                self.journal,
                "\n{}/{} · {module} candidate · {}",
                i + 1,
                routes.len(),
                route.candidate().source
            )
            .unwrap();
            self.power()?;
            self.add_filter(bus.channel(), &bus.filter(Some(target)))?;
            self.inbox.rx = Some(target.1);
            control.check()?;
            let vin_response = if inspection || media {
                self.checked_query(route, control, Read::Vin, until)?
            } else {
                self.read_module(bus, target, Read::Vin)?
            };
            if let Some(data) = vin_response {
                let vin = std::str::from_utf8(&data[3..]).map_err(|_| "Invalid VIN bytes")?;
                let profile = crate::identify(vin.into())
                    .filter(|p| {
                        p.year == year
                            && vin
                                .bytes()
                                .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
                    })
                    .ok_or("Unknown VIN or wrong model year. Survey stopped.")?;
                if profile.engine != engine {
                    return Err("Selected engine mismatch. Survey stopped.".into());
                }
                if identity.as_ref().is_some_and(|earlier| earlier != vin) {
                    return Err("Conflicting VIN. Survey stopped.".into());
                }
                identity = Some(vin.into());
                matched += 1;
                control.report(i, route, "VIN matched · Reading faults · 19 02 AF");
                writeln!(self.journal, "VIN match · {year} {}", profile.engine).unwrap();
                control.check()?;
                let fault_response = if inspection || media {
                    self.checked_query(route, control, Read::Faults, until)?
                } else {
                    self.power()?;
                    control.check()?;
                    self.read_module(bus, target, Read::Faults)?
                };
                if let Some(data) = fault_response {
                    if media && !crate::capture::archive::valid_faults(&data) {
                        return Err("Invalid media fault list. Scan stopped.".into());
                    }
                    answered += 1;
                    let count = (data.len() - 3) / 4;
                    records += count;
                    control.report(i, route, &format!("Fault records · {count} under mask AF"));
                    if inspection {
                        remaining -=
                            self.collect_indexed(route, control, &data, until, remaining)?;
                        self.part_numbers(route, control, until)?;
                    }
                } else {
                    control.report(i, route, &no_reply("Faults", self.inbox.last_negative));
                    if inspection {
                        writeln!(
                            self.journal,
                            "Fault list unavailable · snapshots and part numbers skipped"
                        )
                        .unwrap();
                    }
                }
            } else {
                control.report(i, route, &no_reply("VIN", self.inbox.last_negative));
                writeln!(self.journal, "No verified VIN here · skipped fault request").unwrap();
                if media && i == 0 {
                    return Err("No verified ACM gateway VIN. Remaining routes skipped.".into());
                }
            }
            self.inbox.rx = None;
            self.remove_filter(bus.channel())?;
            control.check()?;
        }
        if identity.is_none() {
            return Err("No matching VIN from any candidate. No faults requested.".into());
        }
        writeln!(self.journal,"\n{} candidates · {matched} VIN matches · {answered} fault replies · {records} records under mask AF. Other responses unknown.",routes.len()).unwrap();
        Ok(())
    }
}
