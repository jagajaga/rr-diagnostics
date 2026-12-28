//! Emissions calibration inventory. Only three fixed Mode 09 request types.
//! The existing Mongoose ISO channel handles flow control.
use super::{ISO, Link, Mode, Pipe, SurveyControl, Transmission, long, word};
use crate::{
    VehicleCapture,
    capture::calibration::{Round, plan},
};
use std::sync::{Arc, atomic::Ordering};
use std::time::{Duration, Instant};

#[uniffi::export]
pub fn calibration_capture(
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
) -> VehicleCapture {
    if !confirmed || control.check().is_err() {
        return VehicleCapture {
            note: if confirmed {
                "Stopped by operator"
            } else {
                "Explicit operator confirmation required"
            }
            .into(),
            log: String::new(),
        };
    }
    let mut result = crate::mongoose::capture(Mode::Calibration(control.clone()), serial);
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}

#[derive(Default)]
pub(super) struct Guard {
    active: Option<Round>,
    deadline: Option<Instant>,
    last: Option<u32>,
    flows: [bool; 2],
}

impl Guard {
    pub(super) fn check(&mut self, packet: &[u8], seq: u16, sent: bool) -> Result<(), String> {
        let op = word(packet, 4);
        if !matches!(op, 9 | 10) {
            return Ok(());
        }
        if word(packet, 0) != 0 || word(packet, 2) != ISO || packet.len() < 20 {
            return Err("Unexpected calibration channel".into());
        }
        let round = self
            .active
            .as_mut()
            .ok_or("Traffic outside the calibration request")?;
        let time = long(packet, 16);
        if self.last.is_some_and(|last| time < last) {
            return Err("Reversed adapter clock during calibration read".into());
        }
        self.last = Some(time);
        let status = long(packet, 12);
        match op {
            10 if !sent && status == 0x106 && word(packet, 6) == seq && packet.len() == 20 => {
                Ok(())
            }
            // Same layout as the adapter-generated flow indication in E2.
            10 if sent
                && status == 0x10e
                && packet.len() == 40
                && packet[20..27] == [64, 0, 0, 0, 0, 0, 7]
                && matches!(packet[27], 0xe0 | 0xe1)
                && packet[28] == 0x30 =>
            {
                let index = usize::from(packet[27] - 0xe0);
                if !round.assembling(index) || self.flows[index] {
                    return Err("Unexpected calibration flow indication".into());
                }
                self.flows[index] = true;
                Ok(())
            }
            9 if sent
                && status == 0
                && (29..=36).contains(&packet.len())
                && packet.len() == 24 + usize::from(word(packet, 22))
                && packet[24..27] == [0, 0, 7]
                && matches!(packet[27], 0xe8 | 0xe9) =>
            {
                let pending = round.frame(
                    f64::from(time) / 1_000_000.,
                    packet[27] - 0xe8,
                    &packet[28..],
                )?;
                if pending {
                    self.deadline = Some(Instant::now() + Duration::from_secs(5));
                } else if round.complete() {
                    self.deadline = None;
                }
                Ok(())
            }
            _ => Err("Unexpected calibration packet, status or transmit confirmation".into()),
        }
    }
}

impl<T: Pipe> Link<'_, T> {
    // Reset P2* only for an accepted 7F 09 78. The cap bounds repeated delays.
    pub(super) fn calibration_wait(&mut self, control: &SurveyControl) -> Result<(), String> {
        let start = Instant::now();
        let base = start + Duration::from_millis(1300);
        let cap = start + Duration::from_secs(12);
        loop {
            control.check()?;
            let limit = self
                .calibration
                .as_ref()
                .and_then(|g| g.deadline)
                .unwrap_or(base)
                .min(cap);
            let Some(frame) = self.next(limit)? else {
                break;
            };
            self.ingest(&frame)?;
        }
        Ok(())
    }

    pub(super) fn read_calibration(&mut self, control: &SurveyControl) -> Result<(), String> {
        let mut step = 0;
        let result = plan(|info, expected| {
            control.check()?;
            let guard = self
                .calibration
                .as_mut()
                .ok_or("Missing calibration guard")?;
            guard.active = Some(Round::new(info, expected));
            guard.flows = [false; 2];
            guard.deadline = None;
            step += 1;
            control.step.store(step, Ordering::Release);
            self.obd_send(&[9, info])?;
            self.calibration_wait(control)?;
            let round = self
                .calibration
                .as_mut()
                .and_then(|g| g.active.take())
                .ok_or("No calibration read")?;
            if self.tx != Transmission::Confirmed || !self.rx.is_empty() {
                return Err("Unconfirmed calibration transmission or incomplete envelope".into());
            }
            let replies = round.finish()?;
            for i in [0u8, 1] {
                self.journal.push_str(&format!(
                    " · 7E{} {}",
                    8 + i,
                    if replies.contains_key(&i) {
                        "answered"
                    } else {
                        "no decoded reply"
                    }
                ));
            }
            self.power()?;
            control.check()?;
            Ok(replies)
        })?;
        self.journal.push_str(&format!("\n{} Mode 09 support replies. Identifiers and verification numbers cannot establish software authenticity.",result.len()));
        Ok(())
    }
}
