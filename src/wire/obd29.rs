//! Single-frame 29-bit emissions reads on the existing raw HS-CAN transport.
//! The query is functional. Never infer a module from the response address,
//! transmit a physical request or attempt another protocol on silence.
use super::{Bus, CAN, Link, Pipe, SurveyControl, Transmission, long, monitor::supports, word};
use std::collections::BTreeMap;
use std::fmt::Write;

const PIDS: [u8; 6] = [4, 5, 11, 12, 13, 16];
pub(super) const FUNCTIONAL: u32 = 0x18db33f1;
pub(super) const RESPONSE: u32 = 0x18daf100;
pub(super) const MASK: u32 = 0x1fffff00;
type Sources = BTreeMap<u8, u32>;

#[derive(Default)]
pub(super) struct Guard {
    // None between requests, including during channel and device close.
    pid: Option<u8>,
    last_time: Option<u32>,
    // Initial masks, then the subset expected to answer each request.
    masks: Sources,
    seen: Sources,
}

impl Guard {
    pub(super) fn check(&mut self, b: &[u8], seq: u16, sent: bool) -> Result<(), String> {
        let op = word(b, 4);
        if !matches!(op, 9 | 10) {
            return Err("Unexpected 29-bit OBD adapter operation".into());
        }
        let pid = self.pid.ok_or("29-bit OBD traffic outside the request")?;
        if word(b, 0) != 0 || word(b, 2) != CAN || b.len() < 20 {
            return Err("Unexpected 29-bit OBD channel".into());
        }
        let status = long(b, 12);
        if op == 10 {
            // The common receiver also checks for one pending transmission.
            if b.len() == 20 && !sent && word(b, 6) == seq && status == 0x106 {
                return Ok(());
            }
            return Err(format!("Unexpected 29-bit OBD indication {status:08X}"));
        }
        if !sent || b.len() != 36 || status != 0x100 || word(b, 20) != 12 || word(b, 22) != 12 {
            return Err("Expected a confirmed 29-bit OBD response with DLC 8".into());
        }
        let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
        self.frame(pid, id, long(b, 16), &b[28..])
    }

    // Shared by the live adapter and the strict log validator. Both callers
    // have already checked the frame is exactly eight bytes.
    fn frame(&mut self, pid: u8, id: u32, time: u32, frame: &[u8]) -> Result<(), String> {
        let source = id as u8;
        if id & !0xff != RESPONSE || source == 0xf1 {
            return Err(format!("Unexpected 29-bit OBD source {id:08X}"));
        }
        if self
            .last_time
            .is_some_and(|last| time < last || (time == last && self.seen.is_empty()))
        {
            return Err("Repeated or reversed 29-bit OBD adapter time".into());
        }
        self.last_time = Some(time);
        if let [3, 0x7f, 1, code, ..] = frame {
            return Err(format!(
                "{id:08X} · PID {pid:02X} · negative response {code:02X}"
            ));
        }
        let length = match pid {
            0 => 6,
            12 | 16 => 4,
            _ => 3,
        };
        // Single frame only. The contents of unused CAN bytes are undefined.
        if frame[..3] != [length, 0x41, pid] {
            return Err(format!(
                "{id:08X} · invalid single-frame reply for PID {pid:02X}"
            ));
        }
        if self.seen.len() >= 8 || self.seen.contains_key(&source) {
            return Err(format!(
                "Duplicate or excessive 29-bit OBD responder {id:08X}"
            ));
        }
        let mask = if pid == 0 {
            u32::from_be_bytes(frame[3..7].try_into().unwrap())
        } else {
            *self
                .masks
                .get(&source)
                .filter(|&&m| supports(m, pid))
                .ok_or_else(|| format!("{id:08X} did not advertise PID {pid:02X}"))?
        };
        self.seen.insert(source, mask);
        Ok(())
    }

    fn finish(&mut self, pid: u8) -> Result<(), String> {
        self.pid = None;
        let seen = std::mem::take(&mut self.seen);
        if seen.is_empty() {
            return Err(format!("No 29-bit OBD reply for PID {pid:02X}"));
        }
        if pid == 0 {
            if self.masks.is_empty() {
                self.masks = seen;
            } else if seen != self.masks {
                return Err("29-bit OBD response addresses or PID masks changed".into());
            }
        } else if let Some((&src, _)) = self
            .masks
            .iter()
            .find(|(src, m)| supports(**m, pid) && !seen.contains_key(src))
        {
            return Err(format!(
                "Missing advertised PID {pid:02X} from 18DAF1{src:02X}"
            ));
        }
        Ok(())
    }
}

impl<T: Pipe> Link<'_, T> {
    fn obd29_window(&mut self, pid: u8, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        self.power()?;
        control.check()?;
        control
            .step
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        // Raw CAN transmit layout as in jlr::tx. Exactly one single frame.
        let mut data = 0x100u32.to_le_bytes().to_vec();
        data.extend(1000u32.to_le_bytes());
        data.extend(12u32.to_le_bytes());
        data.extend(FUNCTIONAL.to_be_bytes());
        data.extend([2, 1, pid, 0, 0, 0, 0, 0]);
        writeln!(self.journal, "{FUNCTIONAL:08X} · 01 {pid:02X}").unwrap();
        self.obd29.as_mut().unwrap().pid = Some(pid);
        self.command(CAN, 8, &data)?;
        self.collect(1300)?;
        if self.tx != Transmission::Confirmed || !self.rx.is_empty() {
            return Err("Incomplete 29-bit OBD transmission or adapter reply".into());
        }
        let guard = self.obd29.as_mut().unwrap();
        if pid == 0 {
            for (src, mask) in &guard.seen {
                writeln!(self.journal, "18DAF1{src:02X} · mask {mask:08X}").unwrap();
            }
        }
        guard.finish(pid)?;
        control.check()
    }

    pub(super) fn read_obd29(&mut self, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        self.obd29 = Some(Guard::default());
        self.start_raw(Bus::Hs29, false)?;
        // Unlike physical UDS, one response window can hold several sources.
        // Guard::check enforces their address family and response boundaries.
        self.discovering = false;
        let mut filter = Bus::Hs29.filter(None);
        filter[8..12].copy_from_slice(&MASK.to_be_bytes());
        filter[12..].copy_from_slice(&RESPONSE.to_be_bytes());
        control.check()?;
        self.add_filter(CAN, &filter)?;
        self.obd29_window(0, control)?;
        let masks = &self.obd29.as_ref().unwrap().masks;
        let sources = masks.len();
        let mask = masks.values().fold(0, |all, m| all | m);
        if masks
            .values()
            .any(|&m| supports(m, 32) && (supports(m, 11) || supports(m, 16)))
        {
            writeln!(
                self.journal,
                "MAP and MAF use default scales. Higher PID ranges were not checked."
            )
            .unwrap();
        }
        let mut count = 0;
        for pid in PIDS {
            if supports(mask, pid) {
                self.obd29_window(pid, control)?;
                count += 1;
            }
        }
        self.obd29_window(0, control)?;
        write!(self.journal, "Matching PID masks · {sources} response addresses · {count} data requests · ECU identities unverified").unwrap();
        Ok(())
    }
}

// A dedicated grant is narrower than the general recording importer.
// Require exactly the unmodified syntax produced by Link::ingest, including
// the width, timestamp precision, padding, final LF and a clean scan header.
pub(super) struct Row {
    pub time: u32,
    pub id: u32,
    pub frame: [u8; 8],
}

pub(super) fn row(line: &str) -> Option<Row> {
    let (time, data) = line.strip_prefix('(')?.split_once(") hs0 ")?;
    let (seconds, fraction) = time.split_once('.')?;
    if fraction.len() != 6
        || (seconds.len() > 1 && seconds.starts_with('0'))
        || !seconds
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let time = seconds
        .parse::<u32>()
        .ok()?
        .checked_mul(1_000_000)?
        .checked_add(fraction.parse::<u32>().ok()?)?;
    let (id, bytes) = data.split_once('#')?;
    if id.len() != 8
        || bytes.len() != 16
        || !id
            .bytes()
            .chain(bytes.bytes())
            .all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'))
    {
        return None;
    }
    let id = u32::from_str_radix(id, 16).ok()?;
    let frame = u64::from_str_radix(bytes, 16).ok()?.to_be_bytes();
    Some(Row { time, id, frame })
}

fn verify(log: &str) -> Option<()> {
    let (header, raw) = log.strip_suffix('\n')?.split_once('\n')?;
    let clean = crate::ScanOutcome {
        operation: "obd29".into(),
        ..Default::default()
    };
    if header.strip_prefix("# rr-scan-v1 ")? != serde_json::to_string(&clean).ok()? {
        return None;
    }
    let rows = raw
        .split('\n')
        .take(65)
        .map(row)
        .collect::<Option<Vec<_>>>()?;
    if !(2..=64).contains(&rows.len()) {
        return None;
    }
    let initial = rows.iter().take_while(|r| r.frame[2] == 0).count();
    // With no advertised data PIDs there are two adjacent mask windows.
    // They must have equal cardinality and exactly the same sources.
    let first = if initial == rows.len() {
        initial / 2
    } else {
        initial
    };
    if !(1..=8).contains(&first) {
        return None;
    }
    let mut guard = Guard::default();
    for r in &rows[..first] {
        guard.frame(0, r.id, r.time, &r.frame).ok()?;
    }
    guard.finish(0).ok()?;
    let mut rest = &rows[first..];
    for pid in PIDS.into_iter().chain([0]) {
        let n = guard
            .masks
            .values()
            .filter(|&&m| pid == 0 || supports(m, pid))
            .count();
        if n == 0 {
            continue;
        }
        let (window, tail) = rest.split_at_checked(n)?;
        for r in window {
            guard.frame(pid, r.id, r.time, &r.frame).ok()?;
        }
        guard.finish(pid).ok()?;
        rest = tail;
    }
    rest.is_empty().then_some(())
}

#[uniffi::export]
pub fn emissions_log(log: String) -> bool {
    log.len() <= 16_384 && verify(&log).is_some()
}
