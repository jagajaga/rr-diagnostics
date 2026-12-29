//! Poll standard current-data PIDs on the existing ISO channel. The initial
//! positive 41 00 response is required for every source we accept.
use super::{Link, Pipe};
use crate::Reading;
use std::collections::BTreeMap;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const PIDS: [u8; 7] = [12, 5, 13, 4, 11, 15, 16];
pub(crate) const MAX_READS: usize = 36;
#[derive(uniffi::Object, Default)]
pub struct MonitorControl {
    used: AtomicBool,
    stopped: AtomicBool,
    pending: Mutex<Vec<Reading>>,
}
#[uniffi::export]
impl MonitorControl {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    pub fn drain(&self) -> Vec<Reading> {
        std::mem::take(&mut *self.pending.lock().unwrap())
    }
}
impl MonitorControl {
    pub(crate) fn begin(&self) -> bool {
        !self.stopped.load(Ordering::Acquire) && !self.used.swap(true, Ordering::AcqRel)
    }
    pub(super) fn publish(&self, values: Vec<Reading>) {
        self.pending.lock().unwrap().extend(values);
    }
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.stopped.load(Ordering::Acquire) {
            Err("Stopped by operator".into())
        } else {
            Ok(())
        }
    }
}
pub(crate) fn supports(mask: u32, pid: u8) -> bool {
    (1..=32).contains(&pid) && mask & (1u32 << (32 - pid)) != 0
}
pub(crate) fn allowed(mask: u32) -> Vec<u8> {
    PIDS.into_iter()
        .filter(|&pid| supports(mask, pid))
        .collect()
}

pub(crate) const SOURCES: [&str; 2] = ["hs0 7E8", "hs0 7E9"];

// The same fixed plan drives the hardware and verifies the recorded replies.
// Control windows require every advertiser. Measurement windows may be partial.
#[derive(Default)]
pub(crate) struct Poll {
    words: BTreeMap<u8, [Option<u32>; 2]>,
    queue: std::collections::VecDeque<u8>,
    last: Option<f64>,
    first: Option<f64>,
}

impl Poll {
    pub(crate) fn word(&self, source: usize, pid: u8) -> Option<u32> {
        self.words.get(&pid)?[source]
    }
    pub(crate) fn advertises(&self, source: usize, pid: u8) -> bool {
        if pid == 0 {
            return self.word(source, 0).is_some();
        }
        let base = (pid - 1) & 0xe0;
        self.word(source, base)
            .is_some_and(|mask| supports(mask, pid - base))
    }
    pub(crate) fn next(&self) -> Option<u8> {
        if self.words.is_empty() {
            Some(0)
        } else {
            self.queue.front().copied()
        }
    }

    fn extend(&mut self, base: u8) -> Result<(), String> {
        let signals =
            allowed(self.word(0, 0).unwrap_or_default() | self.word(1, 0).unwrap_or_default());
        if signals.is_empty() {
            return Err("No supported monitor PIDs in 41 00 replies".into());
        }
        // Only follow an advertised continuation if the same ECU supplies
        // a measurement whose range could be affected.
        if base < 0x40
            && (0..2).any(|s| {
                self.advertises(s, base + 32) && (self.advertises(s, 11) || self.advertises(s, 16))
            })
        {
            self.queue.push_back(base + 32);
            return Ok(());
        }
        let selectors: Vec<_> = super::obd29::SCALE_PIDS
            .into_iter()
            .filter(|&(setting, signal)| {
                (0..2).any(|s| self.advertises(s, setting) && self.advertises(s, signal))
            })
            .map(|pair| pair.0)
            .collect();
        let masks: Vec<_> = [0x40, 0x20, 0]
            .into_iter()
            .filter(|&pid| base != 0 && self.words.contains_key(&pid))
            .collect();
        // Keep the original 37-window cap, including discovery and rechecks.
        let count = MAX_READS - usize::from(base / 32) - masks.len() - 2 * selectors.len();
        self.queue.extend(selectors.iter().copied());
        self.queue.extend(signals.into_iter().cycle().take(count));
        self.queue.extend(selectors.into_iter().rev());
        self.queue.extend(masks);
        Ok(())
    }

    pub(crate) fn accept(&mut self, packets: &[crate::Packet]) -> Result<u8, String> {
        let pid = self.next().ok_or("Unexpected extra OBD reply")?;
        self.queue.pop_front();
        let mut seen = 0u8;
        let mut values = [None; 2];
        let signal = PIDS.contains(&pid);
        for p in packets {
            let i = SOURCES
                .iter()
                .position(|&s| s == p.source)
                .ok_or("Unexpected OBD responder")?;
            if !p.bytes.starts_with(&[0x41, pid])
                || seen & (1 << i) != 0
                || ((pid != 0 || !self.words.is_empty()) && !self.advertises(i, pid))
            {
                return Err(format!(
                    "Conflicting or unadvertised response for PID {pid:02X}"
                ));
            }
            if self
                .last
                .is_some_and(|t| p.time < t || (p.time == t && seen == 0))
                || p.time - *self.first.get_or_insert(p.time) >= 60.
            {
                return Err("Invalid OBD response time or recording time limit reached".into());
            }
            self.last = Some(p.time);
            seen |= 1 << i;
            if signal {
                crate::capture::current_pid(&p.bytes[1..]).ok_or("Malformed OBD measurement")?;
            } else {
                let word = u32::from_be_bytes(
                    p.bytes[2..]
                        .try_into()
                        .map_err(|_| "Malformed OBD support or scale word")?,
                );
                if (matches!(pid, 0x20 | 0x40) && word == 0)
                    || (pid == 0x50 && word & 0xffffff != 0)
                {
                    return Err(format!("Invalid mask or reserved bytes in PID {pid:02X}"));
                }
                values[i] = Some(word);
            }
        }
        if seen == 0 {
            return Err(format!("No reply for PID {pid:02X}"));
        }
        if !signal {
            if let Some(first) = self.words.get(&pid) {
                if values != *first {
                    return Err(format!("Support or scale changed at PID {pid:02X}"));
                }
            } else {
                if pid != 0 && (0..2).any(|i| self.advertises(i, pid) != values[i].is_some()) {
                    return Err(format!("Missing advertised reply for PID {pid:02X}"));
                }
                self.words.insert(pid, values);
                if matches!(pid, 0 | 0x20 | 0x40) {
                    self.extend(pid)?;
                }
            }
        }
        Ok(seen)
    }
    pub(crate) fn reading(&self, source: &str, data: &[u8]) -> Option<(&'static str, f64)> {
        let i = SOURCES.iter().position(|&s| s == source)?;
        if matches!(data.first(), Some(11 | 16)) {
            super::obd29::scaled(data, self.word(i, 0x4f), self.word(i, 0x50))
        } else {
            crate::capture::current_pid(data)
        }
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn record_obd(&mut self, control: &MonitorControl) -> Result<(), String> {
        let mut poll = Poll::default();
        let until = Instant::now() + Duration::from_secs(60);
        while let Some(pid) = poll.next() {
            control.check()?;
            if Instant::now() >= until {
                return Err("OBD recording time limit reached".into());
            }
            let start = self.log.len();
            self.obd_read(&[1, pid])?;
            let a = crate::analyze(self.log[start..].to_string());
            if a.damaged != 0 || a.skipped != 0 || a.truncated {
                return Err(format!("Malformed replies for PID {pid:02X}"));
            }
            poll.accept(&a.packets)?;
            if PIDS.contains(&pid) {
                let samples = a
                    .packets
                    .into_iter()
                    .map(|p| {
                        let (signal, value) = poll.reading(&p.source, &p.bytes[1..])?;
                        Some(Reading {
                            state: None,
                            time: p.time,
                            source: p.source,
                            signal: signal.into(),
                            value,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or("Invalid monitor signal")?;
                control.publish(samples);
            }
        }
        control.check()
    }
}
