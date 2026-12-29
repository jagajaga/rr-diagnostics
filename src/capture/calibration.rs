//! ISO 15031-5:2006 §7.9 and Annex G, ISO 15765-4 layout only.
//! Replay the same read plan over every frame of the log before a dedicated
//! grant. Source addresses and identifiers are observations, not authentication.
use super::{Analysis, parse};
use std::collections::BTreeMap;

pub(crate) const CALIBRATION_LIMIT: usize = 16_384;
const MAX_RECORDS: u8 = 16;

#[derive(Debug, serde::Serialize, uniffi::Record)]
pub struct CalibrationSource {
    pub source: String,
    pub mask: String,
    pub identifiers: Vec<String>,
    pub cvns: Vec<String>,
    pub paired: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Value {
    Support(u32),
    Vin(String),
    Identifiers(Vec<String>),
    Numbers(Vec<String>),
}

fn identifier(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let name = &bytes[..end];
    if name.iter().all(|&b| b == b' ')
        || !name.iter().all(|b| (32..=126).contains(b))
        || bytes[end..].iter().any(|&b| b != 0)
    {
        return None;
    }
    // Preserve printable spaces, including trailing ones, for the repeat check.
    String::from_utf8(name.to_vec()).ok()
}
fn decode(data: &[u8]) -> Option<Value> {
    match data {
        [0x49, 0, mask @ ..] => Some(Value::Support(u32::from_be_bytes(mask.try_into().ok()?))),
        [0x49, 2, 1, bytes @ ..]
            if bytes.len() == 17
                && bytes
                    .iter()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) =>
        {
            let vin = std::str::from_utf8(bytes).ok()?.to_owned();
            crate::identify(vin.clone())?;
            Some(Value::Vin(vin))
        }
        [0x49, 4, n @ 1..=MAX_RECORDS, rest @ ..] if rest.len() == usize::from(*n) * 16 => {
            Some(Value::Identifiers(
                rest.chunks_exact(16)
                    .map(identifier)
                    .collect::<Option<_>>()?,
            ))
        }
        [0x49, 6, n @ 1..=MAX_RECORDS, rest @ ..] if rest.len() == usize::from(*n) * 4 => {
            Some(Value::Numbers(
                rest.chunks_exact(4)
                    .map(|c| format!("{:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2], c[3]))
                    .collect(),
            ))
        }
        _ => None,
    }
}
pub(super) fn describe(data: &[u8]) -> Option<String> {
    Some(match decode(data)? {
        Value::Vin(_) => return None, // VIN display belongs to the identity reader.
        Value::Support(m) => format!("OBD information support mask {m:08X}"),
        Value::Identifiers(ids) => format!("Calibration IDs · {}", ids.join(" · ")),
        Value::Numbers(nums) => format!("Calibration verification numbers · {}", nums.join(" · ")),
    })
}

pub(crate) type Replies = BTreeMap<u8, Value>;
#[derive(Default)]
pub(crate) struct Round {
    info: u8,
    expected: u8,
    answers: Replies,
    pending: [u8; 2],
    pending_at: [Option<f64>; 2],
    started: Option<f64>,
    fragments: [Option<super::Pending>; 2],
}
impl Round {
    pub fn new(info: u8, expected: u8) -> Self {
        Self {
            info,
            expected,
            ..Default::default()
        }
    }
    pub fn complete(&self) -> bool {
        self.expected != 0 && self.answers.len() == self.expected.count_ones() as usize
    }
    pub fn assembling(&self, index: usize) -> bool {
        self.fragments[index].is_some()
    }
    // Returns true only for an accepted response-pending indication.
    pub fn frame(&mut self, time: f64, idx: u8, data: &[u8]) -> Result<bool, String> {
        if idx > 1
            || self.expected != 0 && self.expected & (1 << idx) == 0
            || self.answers.contains_key(&idx)
        {
            return Err("Unexpected or duplicate Mode 09 responder".into());
        }
        let i = usize::from(idx);
        let started = *self.started.get_or_insert(time);
        if !(0.0..=12.0).contains(&(time - started))
            || self.pending_at[i]
                .take()
                .is_some_and(|t| !(0.0..=5.0).contains(&(time - t)))
        {
            return Err("Mode 09 response exceeded the time limit".into());
        }
        let bytes = if let Some(mut f) = self.fragments[i].take() {
            let need = (f.total - f.buf.len()).min(7);
            if data.len() <= need
                || data[0] != (0x20 | f.seq)
                || !(0.0..=1.0).contains(&(time - f.time))
            {
                return Err("Broken Mode 09 multi-frame sequence".into());
            }
            f.buf.extend_from_slice(&data[1..=need]);
            if f.buf.len() < f.total {
                f.time = time;
                f.seq = (f.seq + 1) & 15;
                self.fragments[i] = Some(f);
                return Ok(false);
            }
            f.buf
        } else {
            match data {
                [3, 0x7f, 9, 0x78, ..] if self.info == 6 && self.pending[i] < 4 => {
                    self.pending[i] += 1;
                    self.pending_at[i] = Some(time);
                    return Ok(true);
                }
                [n @ 1..=7, ..] if data.len() > usize::from(*n) => {
                    data[1..=usize::from(*n)].to_vec()
                }
                // Before sending CTS require the complete ISO 15765-4 header,
                // one VIN and the WMI shared by both supported L322 layouts.
                [0x10, 20, 0x49, 2, 1, b'S', b'A', b'L'] if self.info == 2 => {
                    self.fragments[i] = Some(super::Pending {
                        time,
                        total: 20,
                        seq: 1,
                        buf: data[2..].to_vec(),
                    });
                    return Ok(false);
                }
                [
                    hi @ 0x10..=0x1f,
                    lo,
                    0x49,
                    info,
                    n @ 1..=MAX_RECORDS,
                    _,
                    _,
                    _,
                ] if *info == self.info && matches!(*info, 4 | 6) => {
                    let total = usize::from(hi & 15) * 256 + usize::from(*lo);
                    let width = if *info == 4 { 16 } else { 4 };
                    if total < 8 || total != 3 + width * usize::from(*n) {
                        return Err("Unexpected calibration record length".into());
                    }
                    self.fragments[i] = Some(super::Pending {
                        time,
                        total,
                        seq: 1,
                        buf: data[2..].to_vec(),
                    });
                    return Ok(false);
                }
                _ => return Err("Unexpected Mode 09 frame".into()),
            }
        };
        if !bytes.starts_with(&[0x49, self.info]) {
            return Err("Unexpected Mode 09 reply type".into());
        }
        let value = decode(&bytes).ok_or("Malformed Mode 09 data")?;
        self.answers.insert(idx, value);
        Ok(false)
    }
    pub fn finish(self) -> Result<Replies, String> {
        if self.answers.is_empty()
            || self.expected != 0 && !self.complete()
            || self.fragments.iter().any(Option::is_some)
        {
            return Err("Incomplete Mode 09 responses".into());
        }
        Ok(self.answers)
    }
}

// Discover support independently per responder. Never use an identifier or
// verification number as request data. Only the support bits select reads.
pub(crate) fn plan(
    mut read: impl FnMut(u8, u8) -> Result<Replies, String>,
) -> Result<Vec<CalibrationSource>, String> {
    let masks = read(0, 0)?;
    let sources = |info: u8| {
        masks.iter().fold(0u8, |bits, (&idx, value)| match value {
            Value::Support(mask) if mask & (1u32 << (32 - info)) != 0 => bits | (1 << idx),
            _ => bits,
        })
    };
    let (a, b) = (sources(4), sources(6));
    if a | b == 0 {
        return Err("No responder advertised calibration IDs or verification numbers".into());
    }
    let mut ids = if a != 0 { read(4, a)? } else { Replies::new() };
    let mut cvns = if b != 0 { read(6, b)? } else { Replies::new() };
    if a != 0 && ids != read(4, a)? {
        return Err("Calibration identifiers changed during the read".into());
    }
    let mut rows = vec![];
    for (i, value) in masks {
        let Value::Support(mask) = value else {
            return Err("Invalid Mode 09 support".into());
        };
        let identifiers = match ids.remove(&i) {
            Some(Value::Identifiers(v)) => v,
            None => vec![],
            _ => return Err("Expected calibration IDs".into()),
        };
        let numbers = match cvns.remove(&i) {
            Some(Value::Numbers(v)) => v,
            None => vec![],
            _ => return Err("Expected verification numbers".into()),
        };
        rows.push(CalibrationSource {
            source: format!("hs0 7E{}", 8 + i),
            mask: format!("{mask:08X}"),
            paired: !identifiers.is_empty() && identifiers.len() == numbers.len(),
            identifiers,
            cvns: numbers,
        });
    }
    Ok(rows)
}

fn replay(log: &str, a: &Analysis) -> Result<Vec<CalibrationSource>, String> {
    let meta = a.scan_outcome.as_ref().ok_or("No metadata")?;
    if log.len() > CALIBRATION_LIMIT
        || meta.incomplete
        || meta.cleanup_uncertain
        || a.truncated
        || a.damaged != 0
        || a.skipped != 0
    {
        return Err("Incomplete or damaged calibration recording".into());
    }
    let mut frames = log.lines().skip(1).map(parse).peekable();
    let mut last = None;
    let mut missed = [0u8; 2];
    let rows = plan(|info, expected| {
        let mut round = Round::new(info, expected);
        let mut first = true;
        while !round.complete() {
            let Some(Some((time, src, frame))) = frames.peek() else {
                break;
            };
            if info == 0 && !frame.starts_with(&[6, 0x49, 0]) {
                break;
            }
            let idx = match src.as_str() {
                "hs0 7E8" => 0,
                "hs0 7E9" => 1,
                _ => return Err("Wrong calibration source".into()),
            };
            if last.is_some_and(|t| *time < t || first && *time == t) {
                return Err("Reversed calibration time".into());
            }
            last = Some(*time);
            first = false;
            round.frame(*time, idx, frame)?;
            frames.next();
        }
        let answers = round.finish()?;
        for i in [0, 1] {
            missed[usize::from(i)] += u8::from(!answers.contains_key(&i));
        }
        Ok(answers)
    })?;
    if frames.next().is_some() || missed != [meta.missing_primary, meta.missing_secondary] {
        return Err("Unexpected frames or responder counts".into());
    }
    Ok(rows)
}

pub(super) fn summarize(log: &str, a: &mut Analysis) {
    if a.scan_outcome
        .as_ref()
        .is_some_and(|m| m.operation == "cal29")
    {
        if let Some(rows) = crate::wire::cal29::verify(log)
            .filter(|_| !a.truncated && a.damaged == 0 && a.skipped == 0)
        {
            a.calibrations = rows;
        } else {
            a.events
                .push("Incomplete or inconsistent 29-bit calibration inventory".into());
        }
        return;
    }
    if a.scan_outcome
        .as_ref()
        .is_some_and(|m| m.operation == "calibration")
    {
        match replay(log, a) {
            Ok(rows) => a.calibrations = rows,
            Err(e) => a
                .events
                .push(format!("Calibration inventory unconfirmed · {e}")),
        }
    }
}

pub(crate) fn calibration_log(log: &str) -> bool {
    if log.len() > CALIBRATION_LIMIT || !log.starts_with(super::SCAN_HEADER) {
        return false;
    }
    let a = super::analyze(log.into());
    a.scan_outcome.is_some_and(|m| m.operation == "calibration") && !a.calibrations.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOG: &str = include_str!("../../tests/fixtures/obd-calibration.log");

    #[test]
    fn published_mode09_examples() {
        // ISO 15031-5:2006 §7.9.4.2 numeric examples, two 16-byte IDs
        // and two CVNs from the same responder. These are not L322 data.
        assert_eq!(
            decode(b"\x49\x04\x02JMB*36761500\0\0\0\0JMB*4787261111\0\0"),
            Some(Value::Identifiers(vec![
                "JMB*36761500".into(),
                "JMB*4787261111".into()
            ]))
        );
        assert_eq!(
            decode(&[0x49, 6, 2, 0x17, 0x91, 0xbc, 0x82, 0x16, 0xe0, 0x62, 0xbe]),
            Some(Value::Numbers(vec!["1791BC82".into(), "16E062BE".into()]))
        );
        assert_eq!(
            decode(&[0x49, 6, 1, 0x98, 0x12, 0x34, 0x76]),
            Some(Value::Numbers(vec!["98123476".into()]))
        );
        assert!(decode(&[0x49, 6, 0]).is_none());
        assert!(decode(b"\x49\x04\x01                ").is_none());
    }
    #[test]
    fn separate_pending_timers_and_hard_cap() {
        let delay = [3, 0x7f, 9, 0x78];
        let value = [7, 0x49, 6, 1, 0, 0, 0, 1];
        let mut r = Round::new(6, 3);
        assert!(r.frame(0., 0, &delay).unwrap());
        assert!(r.frame(3., 1, &delay).unwrap());
        assert!(r.frame(5.1, 0, &value).is_err());
        let mut r = Round::new(6, 1);
        for t in [0., 4., 8., 12.] {
            assert!(r.frame(t, 0, &delay).unwrap());
        }
        assert!(r.frame(12.1, 0, &value).is_err());
        let mut r = Round::new(6, 1);
        r.frame(0., 0, &delay).unwrap();
        assert!(!r.frame(5., 0, &value).unwrap());
        assert!(r.finish().is_ok());
    }
    #[test]
    fn replay_checks_each_frame_and_rejects_unrelated_bytes() {
        assert!(calibration_log(LOG));
        for invalid in [
            LOG.replacen("22452D41", "22452D43", 1),
            LOG.replacen("3.015000", "3.009000", 1),
            LOG.replace("hs0", "ms0"),
            LOG.replace("7E9#", "000007E9#"),
            LOG.replace("missing_secondary\":0", "missing_secondary\":1"),
            LOG.replace("037F0978", "037F0178"),
            LOG.replace("49001400", "49001000"),
            LOG.replace("10234904", "10234902"),
            LOG.replace("25000000", "26000000"),
            LOG.replace("7.010000", "5.020000"),
            LOG.replace("calibration", "monitor"),
            LOG.replace("cleanup_uncertain\":false", "cleanup_uncertain\":true"),
            format!("{LOG}(8) hs0 7E8#0649001400000000\n"),
            format!("{LOG}(8) ibus 01020304\n"),
            format!("{LOG}{}", " ".repeat(CALIBRATION_LIMIT)),
        ] {
            assert_ne!(invalid, LOG);
            assert!(!calibration_log(&invalid), "{invalid}");
            assert!(super::super::analyze(invalid).calibrations.is_empty());
        }
        assert!(
            super::super::inspect_log(LOG.into(), true)
                .calibrations
                .is_empty()
        );
    }
}
