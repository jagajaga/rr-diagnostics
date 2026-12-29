//! Shared raw 29-bit emissions transport. The selected operation supplies
//! a fixed request sequence. Flow control is issued once per accepted first
//! frame, to its physical source only, after validating the service header.
use super::obd29::{FUNCTIONAL, MASK, RESPONSE};
use super::{Bus, CAN, Link, Pipe, SurveyControl, Transmission, cal29, fault29, long, word};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

enum Read {
    Faults(fault29::Session),
    Inventory(cal29::Inventory),
}
impl Read {
    fn request(&self) -> Option<[u8; 8]> {
        match self {
            Self::Faults(state) => state.request(),
            Self::Inventory(state) => state.request(),
        }
    }
    fn finish(&mut self) -> Result<(), String> {
        match self {
            Self::Faults(state) => state.finish(),
            Self::Inventory(state) => state.finish(),
        }
    }
}

pub(super) struct Guard {
    read: Read,
    awaiting: BTreeSet<u8>,
    extended_until: Option<Instant>,
    active: bool,
    request_confirmed: bool,
    flow: Option<u8>,
}

impl Guard {
    pub(super) fn check(&mut self, b: &[u8], seq: u16, sent: bool) -> Result<(), String> {
        if !self.active || b.len() < 20 || word(b, 0) != 0 || word(b, 2) != CAN {
            return Err("Unexpected 29-bit OBD traffic outside active CAN request".into());
        }
        let status = long(b, 12);
        match word(b, 4) {
            10 if !sent && word(b, 6) == seq && b.len() == 20 && status == 0x106 => {
                if let Some(src) = self.flow.take() {
                    if !self.awaiting.remove(&src) {
                        return Err("Missing flow control target".into());
                    }
                } else if self.request_confirmed {
                    return Err("Duplicate 29-bit OBD request confirmation".into());
                } else {
                    self.request_confirmed = true;
                }
                Ok(())
            }
            9 if self.request_confirmed
                && status == 0x100
                && b.len() == 36
                && word(b, 20) == 12
                && word(b, 22) == 12 =>
            {
                let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
                let f = &b[28..];
                let src = id as u8;
                if self.awaiting.contains(&src) {
                    return Err("Response before flow control confirmation".into());
                }
                let time = long(b, 16);
                match &mut self.read {
                    Read::Faults(state) => state.frame(id, time, f)?,
                    Read::Inventory(state) => {
                        if state.frame(id, time, f)? {
                            self.extended_until = Some(Instant::now() + Duration::from_secs(5));
                        } else if self.extended_until.is_some() && state.complete() {
                            // A pending reply has been resolved at every expected
                            // source. Keep a quiet interval for extra frames.
                            self.extended_until = Some(Instant::now() + Duration::from_millis(100));
                        }
                    }
                }
                if f[0] >> 4 == 1 {
                    self.awaiting.insert(src);
                }
                Ok(())
            }
            _ => Err("Unexpected 29-bit OBD adapter status, confirmation or response".into()),
        }
    }
}

impl<T: Pipe> Link<'_, T> {
    fn segmented_send(
        &mut self,
        id: u32,
        frame: [u8; 8],
        control: &SurveyControl,
    ) -> Result<(), String> {
        let mut data = 0x100u32.to_le_bytes().to_vec();
        data.extend(1000u32.to_le_bytes());
        data.extend(12u32.to_le_bytes());
        data.extend(id.to_be_bytes());
        data.extend(frame);
        control.check()?;
        self.command(CAN, 8, &data)?;
        Ok(())
    }

    fn segmented_window(
        &mut self,
        control: &SurveyControl,
        request: [u8; 8],
    ) -> Result<(), String> {
        control.check()?;
        self.power()?;
        control.check()?;
        control.step.fetch_add(1, Ordering::Release);
        let g = self.segmented.as_mut().unwrap();
        g.active = true;
        g.request_confirmed = false;
        g.extended_until = None;
        writeln!(
            self.journal,
            "{FUNCTIONAL:08X} · {:02X?}",
            &request[1..=usize::from(request[0])]
        )
        .unwrap();
        self.segmented_send(FUNCTIONAL, request, control)?;
        let start = Instant::now();
        let base = start + Duration::from_millis(1300);
        let cap = start + Duration::from_secs(12);
        loop {
            control.check()?;
            let end = self
                .segmented
                .as_ref()
                .unwrap()
                .extended_until
                .unwrap_or(base)
                .max(base)
                .min(cap);
            // Drain complete or fragmented USB messages before issuing a
            // physical CTS. Other sources may respond during a CTS command.
            if self.rx.is_empty() && self.tx == Transmission::Confirmed {
                let g = self.segmented.as_mut().unwrap();
                if let Some(&src) = g.awaiting.first() {
                    if Instant::now() >= end {
                        return Err("Flow control window expired".into());
                    }
                    g.flow = Some(src);
                    let dest = 0x18da00f1 | (u32::from(src) << 8);
                    writeln!(self.journal, "{dest:08X} · ISO-TP flow control").unwrap();
                    self.segmented_send(dest, [0x30, 0, 0, 0, 0, 0, 0, 0], control)?;
                    continue;
                }
            }
            let Some(b) = self.next(end)? else { break };
            self.ingest(&b)?;
        }
        let g = self.segmented.as_mut().unwrap();
        g.active = false;
        if self.tx != Transmission::Confirmed
            || !self.rx.is_empty()
            || g.flow.is_some()
            || !g.awaiting.is_empty()
            || !g.request_confirmed
        {
            return Err("Incomplete 29-bit OBD transmission or adapter reply".into());
        }
        g.read.finish()?;
        control.check()
    }

    pub(super) fn read_fault29(&mut self, control: &SurveyControl) -> Result<(), String> {
        self.read_segmented(control, Read::Faults(Default::default()))
    }

    pub(super) fn read_vin29(&mut self, control: &SurveyControl) -> Result<(), String> {
        self.read_segmented(control, Read::Inventory(cal29::Inventory::vin()))
    }

    pub(super) fn read_cal29(&mut self, control: &SurveyControl) -> Result<(), String> {
        self.read_segmented(control, Read::Inventory(Default::default()))
    }

    fn read_segmented(&mut self, control: &SurveyControl, read: Read) -> Result<(), String> {
        control.check()?;
        self.segmented = Some(Guard {
            read,
            awaiting: BTreeSet::new(),
            extended_until: None,
            active: false,
            request_confirmed: false,
            flow: None,
        });
        self.start_raw(Bus::Hs29, false)?;
        self.discovering = false;
        let mut filter = Bus::Hs29.filter(None);
        filter[8..12].copy_from_slice(&MASK.to_be_bytes());
        filter[12..].copy_from_slice(&RESPONSE.to_be_bytes());
        control.check()?;
        self.add_filter(CAN, &filter)?;
        while let Some(request) = self.segmented.as_ref().unwrap().read.request() {
            self.segmented_window(control, request)?;
        }
        let summary = match &self.segmented.as_ref().unwrap().read {
            Read::Faults(state) => state.summary(),
            Read::Inventory(state) => state.summary(),
        };
        writeln!(self.journal, "{summary}").unwrap();
        Ok(())
    }
}
