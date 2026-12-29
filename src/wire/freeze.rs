//! ISO 15031-5:2006 §7.2. Request only frame zero, one PID per window.
//! Service 01 support says nothing about saved data. Request 02 00 00 first.
use super::{Link, Pipe, long, word};
use super::{Mode, SurveyControl};
use crate::VehicleCapture;
use std::collections::BTreeMap;
use std::sync::{Arc, atomic::Ordering};

pub(crate) const PIDS: [u8; 6] = [4, 5, 11, 12, 13, 16];

#[uniffi::export]
pub fn freeze_capture(
    serial: bool,
    confirmed: bool,
    control: Arc<SurveyControl>,
) -> VehicleCapture {
    if !confirmed || control.check().is_err() {
        return VehicleCapture {
            note: if !confirmed {
                "Explicit operator confirmation required"
            } else {
                "Stopped by operator"
            }
            .into(),
            log: String::new(),
        };
    }
    let mut result = crate::mongoose::capture(Mode::Freeze(control.clone()), serial);
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}

pub(super) enum Window {
    Idle,
    Receiving(u8),
}

impl Window {
    pub(super) fn check(&mut self, packet: &[u8], seq: u16, sent: bool) -> Result<(), String> {
        match (self, word(packet, 4)) {
            (Self::Receiving(_), 10)
                if !sent
                    && packet.len() >= 20
                    && long(packet, 12) == 0x106
                    && word(packet, 6) == seq =>
            {
                Ok(())
            }
            (Self::Receiving(count), 9) if sent && *count < 2 => {
                // All supported replies fit in a single ISO-TP frame. Reject
                // stale packets, unexpected senders, flags and extra replies.
                if !(29..=36).contains(&packet.len())
                    || long(packet, 12) != 0
                    || !matches!(&packet[24..28], [0, 0, 7, 0xe8 | 0xe9])
                    || !(1..=7).contains(&packet[28])
                {
                    return Err("Unexpected single-frame OBD envelope".into());
                }
                *count += 1;
                Ok(())
            }
            (_, 9 | 10) => {
                Err("Unexpected traffic or confirmation during single-frame OBD read".into())
            }
            _ => Ok(()),
        }
    }
}

type Replies = BTreeMap<String, Vec<u8>>;

fn supports(mask: u32, pid: u8) -> bool {
    mask & (1u32 << (32 - pid)) != 0
}

impl<T: Pipe> Link<'_, T> {
    fn frozen_pid(&mut self, pid: u8) -> Result<Replies, String> {
        let start = self.log.len();
        self.obd_read(&[2, pid, 0])?;
        let a = crate::analyze(self.log[start..].to_string());
        if a.damaged != 0 || a.truncated || a.skipped != 0 || !(1..=2).contains(&a.packets.len()) {
            return Err(format!(
                "Missing or malformed frame 00 response for PID {pid:02X}"
            ));
        }
        let mut replies = Replies::new();
        for p in a.packets {
            if !p.bytes.starts_with(&[0x42, pid, 0])
                || p.description.is_none()
                || replies.insert(p.source, p.bytes[3..].to_vec()).is_some()
            {
                return Err(format!("Conflicting frame 00 response for PID {pid:02X}"));
            }
        }
        Ok(replies)
    }

    pub(super) fn read_freeze(&mut self, control: &SurveyControl) -> Result<(), String> {
        let mut step = 0;
        let result = plan(|pid| {
            control.check()?;
            step += 1;
            control.step.store(step, Ordering::Release);
            let r = self.frozen_pid(pid)?;
            control.check()?;
            Ok(r)
        })?;
        self.journal.push_str(result);
        Ok(())
    }
}

// Use the same state transitions to check fresh replies and the exact
// recording approved for an MCP client. The callback never supplies a PID.
pub(crate) fn plan(
    mut read: impl FnMut(u8) -> Result<Replies, String>,
) -> Result<&'static str, String> {
    let mut masks = BTreeMap::new();
    for (src, bytes) in read(0)? {
        let mask = u32::from_be_bytes(
            bytes
                .try_into()
                .map_err(|_| "Invalid Mode 02 support mask")?,
        );
        if supports(mask, 2) {
            masks.insert(src, mask);
        }
    }
    if masks.is_empty() {
        return Err("No responder advertised the frame 00 trigger PID".into());
    }
    let triggers = read(2)?;
    if !triggers.keys().eq(masks.keys()) || triggers.values().any(|b| b.len() != 2) {
        return Err("Frame 00 trigger sources differ from the support replies".into());
    }
    masks.retain(|src, _| triggers[src] != [0, 0]);
    if masks.is_empty() {
        return Ok("\nResponding sources reported no saved frame 00.");
    }
    if masks
        .values()
        .any(|&mask| !PIDS.iter().any(|&pid| supports(mask, pid)))
    {
        return Err("Stored trigger without any of the supported freeze frame readings".into());
    }
    for pid in PIDS {
        let expected = masks
            .iter()
            .filter(|(_, mask)| supports(**mask, pid))
            .map(|(src, _)| src);
        if expected.clone().next().is_none() {
            continue;
        }
        if !read(pid)?.keys().eq(expected) {
            return Err(format!(
                "Frame 00 PID {pid:02X} replies differ from the advertised sources"
            ));
        }
    }
    if read(2)? != triggers {
        return Err("Frame 00 trigger changed during the read".into());
    }
    Ok("\nFrame 00 trigger recheck matched. Capture times reflect retrieval.")
}
