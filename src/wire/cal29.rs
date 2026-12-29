//! Mode 09 over raw 29-bit HS-CAN. The source set comes from 09 00.
//! The approved operation chooses either the software inventory or the
//! independent VIN read. An advertised bit cannot switch between them.
use super::{
    monitor::supports,
    obd29::{RESPONSE, row},
};
use crate::{
    CalibrationSource,
    capture::calibration::{Round, Value},
};
use std::collections::BTreeMap;

const LIMIT: usize = 32768;
const VIN_LIMIT: usize = 4096;

#[derive(Default, Copy, Clone, PartialEq)]
enum Purpose {
    #[default]
    Software,
    Identity,
}

#[derive(Default, Copy, Clone, PartialEq)]
enum Phase {
    #[default]
    Open,
    Vin,
    ConfirmVin,
    Ids,
    Numbers,
    Repeat,
    Close,
    Done,
}

#[derive(Default)]
pub(super) struct Inventory {
    phase: Phase,
    purpose: Purpose,
    identity: Option<(u8, String)>,
    sources: BTreeMap<u8, CalibrationSource>,
    // Each address has its own sequence and pending deadlines. Slot zero is
    // local to one Round and has no implied association with an 11-bit ID.
    rounds: BTreeMap<u8, Round>,
    start: Option<u32>,
    last: Option<u32>,
}

impl Inventory {
    pub(super) fn vin() -> Self {
        Self {
            purpose: Purpose::Identity,
            ..Self::default()
        }
    }

    fn info(&self) -> Option<u8> {
        match self.phase {
            Phase::Open | Phase::Close => Some(0),
            Phase::Vin | Phase::ConfirmVin => Some(2),
            Phase::Ids | Phase::Repeat => Some(4),
            Phase::Numbers => Some(6),
            Phase::Done => None,
        }
    }

    pub(super) fn request(&self) -> Option<[u8; 8]> {
        Some([2, 9, self.info()?, 0, 0, 0, 0, 0])
    }

    fn expects(&self, src: u8, info: u8) -> bool {
        self.sources.get(&src).is_some_and(|s| {
            info == 0 || u32::from_str_radix(&s.mask, 16).is_ok_and(|mask| supports(mask, info))
        })
    }
    fn count(&self, info: u8) -> usize {
        self.sources
            .keys()
            .filter(|&&src| self.expects(src, info))
            .count()
    }
    pub(super) fn complete(&self) -> bool {
        self.phase != Phase::Open
            && self
                .info()
                .is_some_and(|i| self.rounds.len() == self.count(i))
            && self.rounds.values().all(Round::complete)
    }

    pub(super) fn frame(&mut self, id: u32, time: u32, f: &[u8]) -> Result<bool, String> {
        let src = id as u8;
        let info = self
            .info()
            .ok_or("Unexpected traffic after Mode 09 inventory")?;
        if id & !0xff != RESPONSE
            || matches!(src, 0xf1 | 0xff)
            || self.phase != Phase::Open && !self.expects(src, info)
            || self.rounds.len() == 8 && !self.rounds.contains_key(&src)
        {
            return Err(format!("Unexpected Mode 09 source {id:08X}"));
        }
        if self
            .last
            .is_some_and(|last| time < last || time == last && self.start.is_none())
        {
            return Err("Invalid Mode 09 adapter timestamp".into());
        }
        let start = *self.start.get_or_insert(time);
        let elapsed = time - start;
        if elapsed > 12_000_000 {
            return Err("Mode 09 window exceeded twelve seconds".into());
        }
        self.last = Some(time);
        self.rounds
            .entry(src)
            .or_insert_with(|| Round::new(info, 1))
            .frame(f64::from(elapsed) / 1_000_000., 0, f)
    }

    pub(super) fn finish(&mut self) -> Result<(), String> {
        if self.rounds.is_empty() || self.phase != Phase::Open && !self.complete() {
            return Err("Missing or incomplete advertised Mode 09 reply".into());
        }
        for (src, r) in std::mem::take(&mut self.rounds) {
            let value = r.finish()?.remove(&0).ok_or("Missing source reply")?;
            match (self.phase, value) {
                (Phase::Open, Value::Support(mask)) => {
                    self.sources.insert(
                        src,
                        CalibrationSource {
                            source: format!("hs0 18DAF1{src:02X}"),
                            mask: format!("{mask:08X}"),
                            identifiers: vec![],
                            cvns: vec![],
                            paired: false,
                        },
                    );
                }
                (Phase::Vin, Value::Vin(vin)) => self.identity = Some((src, vin)),
                (Phase::ConfirmVin, Value::Vin(vin)) => {
                    if self.identity.as_ref() != Some(&(src, vin)) {
                        return Err("Mode 09 VIN changed between requests".into());
                    }
                }
                (Phase::Ids, Value::Identifiers(ids)) => {
                    self.sources.get_mut(&src).unwrap().identifiers = ids
                }
                (Phase::Numbers, Value::Numbers(nums)) => {
                    self.sources.get_mut(&src).unwrap().cvns = nums
                }
                (Phase::Repeat, Value::Identifiers(ids))
                    if ids == self.sources[&src].identifiers => {}
                (Phase::Close, Value::Support(mask))
                    if format!("{mask:08X}") == self.sources[&src].mask =>
                {
                    let s = self.sources.get_mut(&src).unwrap();
                    s.paired = !s.identifiers.is_empty() && s.identifiers.len() == s.cvns.len();
                }
                _ => return Err("Mode 09 identifier or support mask changed".into()),
            }
        }
        self.start = None;
        self.phase = match self.phase {
            Phase::Open if self.purpose == Purpose::Identity => {
                // Be conservative on a functional bus. An ambiguous set of
                // providers cannot supply a unique vehicle identity.
                if self.count(2) != 1 {
                    return Err("Expected exactly one address advertising Mode 09 VIN".into());
                }
                Phase::Vin
            }
            Phase::Vin => Phase::ConfirmVin,
            Phase::ConfirmVin => Phase::Close,
            Phase::Open if self.count(4) > 0 => Phase::Ids,
            Phase::Open | Phase::Ids if self.count(6) > 0 => Phase::Numbers,
            Phase::Open => return Err("No calibration information advertised".into()),
            Phase::Ids => Phase::Repeat,
            Phase::Numbers if self.count(4) > 0 => Phase::Repeat,
            Phase::Numbers | Phase::Repeat => Phase::Close,
            Phase::Close => Phase::Done,
            Phase::Done => return Err("Unexpected additional window".into()),
        };
        Ok(())
    }

    pub(super) fn summary(&self) -> String {
        if let Some((src, _)) = self.identity.as_ref() {
            return format!(
                "18DAF1{src:02X} · repeated Mode 09 VIN and support masks agree. Compare the VIN to the vehicle. No fault requests."
            );
        }
        format!(
            "{} Mode 09 responder(s) · support masks rechecked. Software authenticity unverified.",
            self.sources.len()
        )
    }
}

fn replay(log: &str, purpose: Purpose) -> Option<Inventory> {
    let (operation, limit) = match purpose {
        Purpose::Software => ("cal29", LIMIT),
        Purpose::Identity => ("vin29", VIN_LIMIT),
    };
    if log.len() > limit {
        return None;
    }
    let (header, raw) = log.strip_suffix('\n')?.split_once('\n')?;
    let clean = crate::ScanOutcome {
        operation: operation.into(),
        ..Default::default()
    };
    if header.strip_prefix("# rr-scan-v1 ")? != serde_json::to_string(&clean).ok()? {
        return None;
    }
    let mut s = Inventory {
        purpose,
        ..Default::default()
    };
    for line in raw.split('\n') {
        let r = row(line)?;
        if s.phase == Phase::Open && !r.frame.starts_with(&[6, 0x49, 0]) || s.complete() {
            s.finish().ok()?;
        }
        s.frame(r.id, r.time, &r.frame).ok()?;
    }
    if s.phase != Phase::Close {
        return None;
    }
    s.finish().ok()?;
    Some(s)
}

pub(crate) fn verify(log: &str) -> Option<Vec<CalibrationSource>> {
    Some(
        replay(log, Purpose::Software)?
            .sources
            .into_values()
            .collect(),
    )
}

pub(crate) fn vin_evidence(log: &str, a: &crate::Analysis) -> crate::VinSearchEvidence {
    let confirmed = replay(log, Purpose::Identity)
        .and_then(|state| state.identity)
        .filter(|(_, vin)| {
            !a.truncated
                && a.damaged == 0
                && a.skipped == 0
                && a.sequence_gaps == 0
                && a.vins.as_slice() == std::slice::from_ref(vin)
        })
        .and_then(|(src, vin)| crate::identify(vin).map(|p| (src, p)));
    match confirmed {
        Some((src, profile)) => crate::VinSearchEvidence {
            source: Some(format!("hs0 18DAF1{src:02X}")),
            step: None,
            reason: format!(
                "29-bit OBD · 18DAF1{src:02X} · {} {} candidate · VIN matched twice. Verify on vehicle.",
                profile.year, profile.engine
            ),
            profile: Some(profile),
        },
        None => crate::VinSearchEvidence {
            profile: None,
            source: None,
            step: None,
            reason: "No automatic profile · incomplete or inconsistent 29-bit OBD VIN read".into(),
        },
    }
}

#[uniffi::export]
pub fn vin29_log(log: String) -> bool {
    replay(&log, Purpose::Identity).is_some_and(|s| s.identity.is_some())
}

#[uniffi::export]
pub fn cal29_log(log: String) -> bool {
    verify(&log).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    const LOG: &str = include_str!("../../tests/fixtures/cal29.log");
    const STANDARD: &str = include_str!("../../tests/fixtures/obd-calibration.log");

    #[test]
    fn exact_recording_and_separate_grants() {
        assert!(cal29_log(LOG.into()));
        assert!(!crate::calibration_log(LOG.into()));
        assert!(!cal29_log(STANDARD.into()));
        assert!(!cal29_log(STANDARD.replace("calibration", "cal29")));
        assert!(!crate::calibration_log(LOG.replace("cal29", "calibration")));
        assert!(crate::inspect_log(LOG.into(), true).calibrations.is_empty());
        for i in 0..LOG.len() {
            assert!(verify(&LOG[..i]).is_none(), "prefix {i}");
        }
        for (from, to) in [
            ("cal29", "fault29"),
            ("false", "true"),
            ("hs0", "ms0"),
            ("18DAF110", "98DAF110"),
            ("18DAF110", "18DAF1FF"),
            ("18DAF110", "18DAF1F1"),
            ("1.010000", "1.01000"),
            ("3.010000", "1.015000"),
            ("037F0978", "037F097F"),
            ("5.010000", "4.999999"),
            (
                "9.010000) hs0 18DAF110#06490014",
                "9.010000) hs0 18DAF110#06490004",
            ),
            ("7.020000) hs0 18DAF110#214F", "7.020000) hs0 18DAF110#214E"),
            ("0649001400000000", "0649000000000000"),
            ("5.015000", "5.0150000"),
        ] {
            let bad = LOG.replace(from, to);
            assert_ne!(bad, LOG);
            assert!(verify(&bad).is_none(), "{from} {to}");
            assert!(crate::analyze(bad).calibrations.is_empty());
        }
        for (n, line) in LOG.split_inclusive('\n').enumerate() {
            let bad = LOG.replacen(line, "", 1);
            // 7F 09 78 is optional. Every other frame is required.
            assert_eq!(
                verify(&bad).is_some(),
                line.contains("037F0978"),
                "removed {n}"
            );
        }
    }

    fn emit(log: &mut String, t: &mut u32, src: u8, frame: &[u8]) {
        *t += 1;
        let mut bytes = [0xaa; 8];
        bytes[..frame.len()].copy_from_slice(frame);
        writeln!(
            log,
            "(4000.{:06}) hs0 18DAF1{src:02X}#{:016X}",
            *t,
            u64::from_be_bytes(bytes)
        )
        .unwrap();
    }
    fn reply(log: &mut String, t: &mut u32, src: u8, bytes: &[u8]) {
        let mut first = vec![0x10 | ((bytes.len() >> 8) as u8), bytes.len() as u8];
        first.extend(&bytes[..6]);
        emit(log, t, src, &first);
        for (i, piece) in bytes[6..].chunks(7).enumerate() {
            let mut cf = vec![0x20 | (((i + 1) & 15) as u8)];
            cf.extend(piece);
            emit(log, t, src, &cf);
        }
    }

    #[test]
    fn full_capacity_and_sequence_wrap() {
        let mut log = LOG.split_inclusive('\n').next().unwrap().to_string();
        let mut t = 0;
        for info in [0, 4, 6, 4, 0] {
            for src in 0x10..=0x17 {
                if info == 0 {
                    emit(&mut log, &mut t, src, &[6, 0x49, 0, 0x14, 0, 0, 0]);
                    continue;
                }
                let mut payload = vec![0x49, info, 16];
                if info == 4 {
                    for i in 0..16 {
                        payload.extend(format!("ID{src:02X}{i:012}").as_bytes());
                    }
                } else {
                    for _ in 0..4 {
                        emit(&mut log, &mut t, src, &[3, 0x7f, 9, 0x78]);
                    }
                    for i in 0..16 {
                        payload.extend([0, 0, src, i]);
                    }
                }
                reply(&mut log, &mut t, src, &payload);
            }
        }
        assert!(log.len() <= LIMIT, "{} bytes", log.len());
        let a = crate::analyze(log);
        assert_eq!((a.damaged, a.skipped, a.calibrations.len()), (0, 0, 8));
        assert!(
            a.calibrations
                .iter()
                .all(|s| s.paired && s.identifiers.len() == 16)
        );
        assert_eq!(a.calibrations[7].cvns[15], "0000170F");
        assert_eq!(a.calibrations[0].identifiers[15], "ID10000000000015");
    }
}
