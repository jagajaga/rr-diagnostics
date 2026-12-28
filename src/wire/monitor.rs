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

const PIDS: [u8; 6] = [12, 5, 13, 4, 11, 16];
const MAX_READS: usize = 36;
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
    pub(super) fn check(&self) -> Result<(), String> {
        if self.stopped.load(Ordering::Acquire) {
            Err("Stopped by operator".into())
        } else {
            Ok(())
        }
    }
}
fn supports(mask: u32, pid: u8) -> bool {
    (1..=32).contains(&pid) && mask & (1u32 << (32 - pid)) != 0
}
impl<T: Pipe> Link<'_, T> {
    fn window(&mut self, pid: u8) -> Result<crate::Analysis, String> {
        let start = self.log.len();
        self.obd_read(&[1, pid])?;
        let a = crate::analyze(self.log[start..].to_string());
        if a.damaged != 0
            || a.skipped != 0
            || a.truncated
            || a.packets.is_empty()
            || a.packets.len() > 2
        {
            return Err(format!(
                "Missing, malformed or excessive replies for PID {pid:02X}"
            ));
        }
        let mut sources = std::collections::BTreeSet::new();
        for p in &a.packets {
            if !matches!(p.source.as_str(), "hs0 7E8" | "hs0 7E9")
                || !sources.insert(&p.source)
                || !p.bytes.starts_with(&[0x41, pid])
                || p.description.is_none()
            {
                return Err(format!("Conflicting response for PID {pid:02X}"));
            }
        }
        Ok(a)
    }
    pub(super) fn record_obd(&mut self, control: &MonitorControl) -> Result<(), String> {
        control.check()?;
        let mut masks = BTreeMap::new();
        for p in self.window(0)?.packets {
            let mask = u32::from_be_bytes(p.bytes[2..].try_into().map_err(|_| "Invalid PID mask")?);
            masks.insert(p.source, mask);
        }
        let allowed = PIDS
            .into_iter()
            .filter(|&pid| masks.values().any(|&m| supports(m, pid)))
            .collect::<Vec<_>>();
        if allowed.is_empty() {
            return Err("No supported monitor PIDs in 41 00 replies".into());
        }
        let until = Instant::now() + Duration::from_secs(60);
        for pid in allowed.into_iter().cycle().take(MAX_READS) {
            control.check()?;
            if Instant::now() >= until {
                break;
            }
            let a = self.window(pid)?;
            if a.samples.len() != a.packets.len()
                || a.samples.iter().any(|r| {
                    !masks
                        .get(&r.source)
                        .is_some_and(|&mask| supports(mask, pid))
                })
            {
                return Err(format!("PID {pid:02X} not advertised by responding source"));
            }
            control.publish(a.samples);
        }
        Ok(())
    }
}
