//! Separate opt-in read for addresses where F190 is unavailable. Establish
//! vehicle identity at the two fixed HS routes before any fault requests.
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
        let Some(bytes) = self.checked_query(route, control, Read::Vin, Some(until))? else {
            return Ok(match self.inbox.last_negative {
                None => Identity::Silent,
                Some(0) => return Err("Invalid zero refusal code".into()),
                Some(nrc) => Identity::Refused(nrc),
            });
        };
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
            self.address_filter(route, control)?;
            *status = self.address_vin(route, control, until, year, engine, &mut vin)?;
            self.inbox.rx = None;
            self.remove_filter(route.bus.channel())?;
        }
        if vin.is_none() {
            return Err(
                "No matching VIN from parking brake or powertrain. No faults requested.".into(),
            );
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
            self.address_filter(route, control)?;
            let id = match opening.get(i) {
                Some(&status) => status,
                None => self.address_vin(route, control, until, year, engine, &mut vin)?,
            };
            let matched = match id {
                Identity::Matched => true,
                Identity::Silent => false,
                Identity::Refused(nrc) => {
                    writeln!(self.journal, "VIN refusal · {nrc:02X}").unwrap();
                    false
                }
            };
            if matches!(id, Identity::Refused(n) if !matches!(n, 0x11 | 0x31)) {
                writeln!(self.journal, "No verified VIN here · skipped fault request").unwrap();
            } else {
                if !matched {
                    writeln!(self.journal, "Address only · no matching module VIN").unwrap();
                }
                if let Some(data) = self.checked_query(route, control, Read::Faults, Some(until))? {
                    if !crate::capture::archive::valid_faults(&data) {
                        return Err("Ambiguous fault list. Address scan stopped.".into());
                    }
                    answered += 1;
                    if !matched {
                        unconfirmed += 1;
                    }
                } else if self.inbox.last_negative == Some(0) {
                    return Err("Invalid zero refusal code".into());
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
