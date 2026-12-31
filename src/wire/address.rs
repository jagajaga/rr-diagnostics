//! Separate opt-in read for addresses where F190 is unavailable. Establish
//! vehicle identity on fixed HS routes before any fault requests.
//! A fault reply alone never authorizes other operations on the responder.
use super::{
    Link, Pipe, SurveyControl,
    jlr::Read,
    survey::{Route, plan},
};
use std::{
    fmt::Write,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
enum Identity {
    Blank,
    Matched,
    Silent,
    Refused(u8),
}

impl<T: Pipe> Link<'_, T> {
    fn address_filter(&mut self, route: Route, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        self.power()?;
        self.add_filter(route.bus.channel(), &route.bus.filter(Some(route.target)))?;
        self.inbox.rx = Some(route.target.1);
        Ok(())
    }

    fn address_vin(
        &mut self,
        route: Route,
        control: &SurveyControl,
        until: Instant,
        year: u16,
        engine: &str,
        vin: &mut Option<String>,
    ) -> Result<Identity, String> {
        let read = if year == 2008
            && engine == "3.6 TDV8"
            && (self.automatic
                || matches!(
                    route.module,
                    "PBM" | "PCM" | "VDM" | "SASM" | "RCM" | "TPM" | "TCCM" | "FLM"
                )) {
            Read::SurveyVin2008
        } else {
            Read::Vin
        };
        let Some(bytes) = self.checked_query(route, control, read, Some(until))? else {
            return Ok(match self.inbox.last_negative {
                None => Identity::Silent,
                Some(0) => return Err("Invalid zero refusal code".into()),
                Some(nrc) => Identity::Refused(nrc),
            });
        };
        if year == 2008
            && engine == "3.6 TDV8"
            && route.module == "FLM"
            && vin.is_some()
            && crate::capture::partial_lighting_vin(&bytes)
        {
            writeln!(self.journal, "FLM returned only a VIN prefix").unwrap();
            return Ok(Identity::Blank);
        }
        if year == 2008
            && engine == "3.6 TDV8"
            && route.module == "TCCM"
            && vin.is_some()
            && crate::capture::blank_transfer_vin(&bytes)
        {
            writeln!(self.journal, "Transfer case returned a blank VIN").unwrap();
            return Ok(Identity::Blank);
        }
        let observed = std::str::from_utf8(&bytes[3..]).map_err(|_| "Invalid VIN bytes")?;
        if !observed
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
            || !crate::identify(observed.into())
                .is_some_and(|p| p.year == year && p.engine == engine)
        {
            return Err("Unknown VIN or profile mismatch. Address scan stopped.".into());
        }
        if vin.as_ref().is_some_and(|v| v != observed) {
            return Err("Conflicting VIN. Address scan stopped.".into());
        }
        *vin = Some(observed.into());
        Ok(Identity::Matched)
    }

    pub(super) fn address_scan(
        &mut self,
        year: u16,
        engine: &str,
        control: &SurveyControl,
        expected: Option<&str>,
    ) -> Result<(), String> {
        let routes = plan(year);
        let [pbm, pcm, ..] = routes.as_slice() else {
            return Err("No address scan for this model year".into());
        };
        if pbm.module != "PBM" || pcm.module != "PCM" || pbm.bus.medium() || pbm.bus != pcm.bus {
            return Err("Missing opening VIN routes".into());
        }
        control.check()?;
        let until = Instant::now() + Duration::from_secs(120);
        let mut vin = None;
        let mut opening = [Identity::Silent; 2];
        writeln!(
            self.journal,
            "\n{year} · fault scan by address · checking parking brake and powertrain VINs first"
        )
        .unwrap();
        self.start_raw(pbm.bus, false)?;
        for (route, status) in routes.iter().copied().zip(&mut opening) {
            control.activity(format!(
                "{} · HS {:X} · Checking VIN",
                route.module, route.target.0
            ));
            self.address_filter(route, control)?;
            *status = self.address_vin(route, control, until, year, engine, &mut vin)?;
            self.inbox.rx = None;
            self.remove_filter(route.bus.channel())?;
        }
        // The 2008 diesel returned the same VIN on both routes repeatedly
        // while the first pair were busy or silent. Require both controls
        // before any fault request, and reuse these reads later in the pass.
        let alternate = vin.is_none();
        if alternate {
            if year != 2008
                || engine != "3.6 TDV8"
                || !opening
                    .iter()
                    .all(|id| matches!(id, Identity::Silent | Identity::Refused(0x21)))
            {
                return Err(
                    "No matching VIN from parking brake or powertrain. No faults requested.".into(),
                );
            }
            for address in [0x60, 0x2b] {
                let route = routes
                    .iter()
                    .copied()
                    .find(|r| r.bus == pbm.bus && r.target.1 == 0x18daf100 | address)
                    .ok_or("Missing backup VIN route")?;
                control.activity(format!(
                    "{} · HS {:X} · Check both backup VINs",
                    route.module, route.target.0
                ));
                self.address_filter(route, control)?;
                let id = self.address_vin(route, control, until, year, engine, &mut vin)?;
                self.inbox.rx = None;
                self.remove_filter(route.bus.channel())?;
                if !matches!(id, Identity::Matched) {
                    return Err(
                        "Need matching cluster and suspension VINs. No faults requested.".into(),
                    );
                }
            }
            writeln!(
                self.journal,
                "Cluster and suspension VINs match · 2008 3.6 TDV8"
            )
            .unwrap();
        }
        if expected.is_some() && vin.as_deref() != expected {
            return Err("Diagnostic VIN differs from the broadcast. No faults requested.".into());
        }
        let mut current = pbm.bus;
        let mut answered = 0;
        let mut unconfirmed = 0;
        for (i, &route) in routes.iter().enumerate() {
            control.check()?;
            if Instant::now() >= until {
                return Err("Address scan time limit reached".into());
            }
            if current != route.bus {
                let node = self.channel.take().ok_or("Missing HS channel")?;
                self.command(node, 7, &[]).map_err(|e| {
                    format!("HS close failed · {e}. MS skipped. Cleanup uncertain.")
                })?;
                self.power()?;
                control.check()?;
                self.start_raw(route.bus, false)?;
                current = route.bus;
            }
            control
                .step
                .store(i as u32 + 1, std::sync::atomic::Ordering::Release);
            writeln!(
                self.journal,
                "\n{}/{} · {} candidate · {}",
                i + 1,
                routes.len(),
                route.module,
                route.candidate().source
            )
            .unwrap();
            control.report(i, route, "Checking address");
            self.address_filter(route, control)?;
            let id = match opening.get(i) {
                Some(&status) => status,
                None if alternate
                    && route.bus == pbm.bus
                    && matches!(route.target.1, 0x18daf160 | 0x18daf12b) =>
                {
                    Identity::Matched
                }
                None => self.address_vin(route, control, until, year, engine, &mut vin)?,
            };
            let matched = match id {
                Identity::Matched => true,
                Identity::Silent | Identity::Blank => false,
                Identity::Refused(nrc) => {
                    writeln!(self.journal, "VIN refusal · {nrc:02X}").unwrap();
                    false
                }
            };
            if matches!(id, Identity::Refused(n) if !matches!(n, 0x11 | 0x31)) {
                control.report(i, route, "VIN refused · Faults skipped");
                writeln!(self.journal, "No verified VIN here · skipped fault request").unwrap();
            } else {
                if !matched {
                    writeln!(self.journal, "Address only · no matching module VIN").unwrap();
                }
                control.report(
                    i,
                    route,
                    if matched {
                        "VIN matched · Reading faults"
                    } else {
                        "Address only · Reading faults"
                    },
                );
                if let Some(data) = self.checked_query(route, control, Read::Faults, Some(until))? {
                    if !crate::capture::archive::valid_faults(&data)
                        && !crate::capture::address::pcm_records(
                            year,
                            engine,
                            &route.candidate().source,
                            &data,
                        )
                    {
                        return Err("Ambiguous fault list. Address scan stopped.".into());
                    }
                    control.report(
                        i,
                        route,
                        &format!(
                            "{} · {} fault records",
                            if matched {
                                "VIN matched"
                            } else {
                                "Address only"
                            },
                            (data.len() - 3) / 4
                        ),
                    );
                    answered += 1;
                    if !matched {
                        unconfirmed += 1;
                    }
                } else if self.inbox.last_negative == Some(0) {
                    return Err("Invalid zero refusal code".into());
                } else {
                    control.report(
                        i,
                        route,
                        &super::survey::no_reply("Faults", self.inbox.last_negative),
                    );
                }
            }
            self.inbox.rx = None;
            self.remove_filter(current.channel())?;
            control.check()?;
        }
        writeln!(self.journal,"{answered} fault lists · {unconfirmed} without a local VIN. Missing replies leave fault status unknown.").unwrap();
        Ok(())
    }
}
