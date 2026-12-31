//! Single-frame 29-bit emissions reads on the existing raw HS-CAN transport.
//! The query is functional. Never infer a module from the response address,
//! transmit a physical request or attempt another protocol on silence.
use super::{Bus, CAN, Link, Pipe, SurveyControl, Transmission, long, monitor::supports, word};
use super::{MonitorControl, monitor::MAX_READS};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::{Duration, Instant};

const PIDS: [u8; 13] = [
    0x04, 0x05, 0x0b, 0x0c, 0x0d, 0x0f, 0x10, 0x1c, 0x21, 0x23, 0x33, 0x42, 0x59,
];
const READINESS: [u8; 6] = [1, 0x30, 0x31, 0x41, 0x4d, 0x4e];
#[derive(Clone, Copy, Default, PartialEq)]
enum Plan {
    #[default]
    Snapshot,
    Stream,
    Readiness,
}
const BASES: [u8; 3] = [0, 0x20, 0x40];
// J1979 (May 2007) Tables B60 and B61. Selectors are per responding ECU.
pub(super) const SCALE_PIDS: [(u8, u8); 2] = [(0x4f, 0x0b), (0x50, 0x10)];
const MAX_SOURCES: usize = 8;
const RECORDING_BUDGET: Duration = Duration::from_secs(60);
pub(super) enum Job<'a> {
    Snapshot(&'a SurveyControl),
    Readiness(&'a SurveyControl),
    Stream(&'a MonitorControl, Instant),
}

impl<'a> Job<'a> {
    pub(super) fn stream(control: &'a MonitorControl) -> Self {
        Self::Stream(control, Instant::now() + RECORDING_BUDGET)
    }

    fn check(&self) -> Result<(), String> {
        match self {
            Self::Snapshot(c) | Self::Readiness(c) => c.check(),
            Self::Stream(c, deadline) => {
                c.check()?;
                if Instant::now() >= *deadline {
                    return Err("29-bit OBD recording time limit reached".into());
                }
                Ok(())
            }
        }
    }
}

pub(super) const FUNCTIONAL: u32 = 0x18db33f1;
pub(super) const RESPONSE: u32 = 0x18daf100;
pub(super) const MASK: u32 = 0x1fffff00;
type Sources = BTreeMap<u8, u32>;

#[derive(Default)]
pub(crate) struct Scales {
    // Retain the whole word for the closing recheck, including 4F bytes A..C.
    pressure: Sources,
    airflow: Sources,
}

impl Scales {
    // Source labels come from parse() for a validated 18DAF1xx response.
    pub(crate) fn reading(&self, source: &str, data: &[u8]) -> Option<(&'static str, f64)> {
        let address = u8::from_str_radix(source.strip_prefix("hs0 18DAF1")?, 16).ok()?;
        scaled(
            data,
            self.pressure.get(&address).copied(),
            self.airflow.get(&address).copied(),
        )
    }
}

// SAE J1979 Tables B60/B61 apply to both address widths. The transport
// verifies which selectors belong to a responder before calling this.
pub(crate) fn scaled(
    data: &[u8],
    pressure: Option<u32>,
    airflow: Option<u32>,
) -> Option<(&'static str, f64)> {
    match data {
        [0x0b, raw] => {
            let d = pressure.unwrap_or_default() as u8;
            if d == 0 {
                Some(("MAP kPa (default scale)", f64::from(*raw)))
            } else {
                Some((
                    "MAP kPa (PID 4F)",
                    f64::from(*raw) * f64::from(d) * 10. / 255.,
                ))
            }
        }
        [0x10, high, low] => {
            let a = airflow.unwrap_or_default() >> 24;
            let raw = f64::from(u16::from_be_bytes([*high, *low]));
            if a == 0 {
                Some(("MAF g/s (default scale)", raw / 100.))
            } else {
                Some(("MAF g/s (PID 50)", raw * f64::from(a) * 10. / 65535.))
            }
        }
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Guard {
    // None between requests, including during channel and device close.
    pid: Option<u8>,
    last_time: Option<u32>,
    first_time: Option<u32>,
    plan: Plan,
    readiness: BTreeMap<u8, crate::capture::readiness::Raw>,
    // A separate immutable support bitmap per range and responder.
    masks: [Sources; BASES.len()],
    seen: Sources,
    refusals: BTreeMap<u8, u8>,
    scales: Scales,
}

impl Guard {
    // Freeze the plan only after all advertised mask ranges are known.
    // The recorder omits the compliance category and distance counter.
    fn remaining(&self) -> Result<Vec<u8>, String> {
        let active = |pid: &u8| self.expected(*pid).next().is_some();
        if self.plan == Plan::Readiness {
            if !active(&1) && !active(&0x41) {
                return Err("No advertised readiness PID 01 or 41".into());
            }
            return Ok(READINESS
                .into_iter()
                .chain(BASES.into_iter().rev())
                .filter(active)
                .collect());
        }
        let data: Vec<_> = PIDS
            .into_iter()
            .filter(active)
            .filter(|pid| self.plan != Plan::Stream || !matches!(pid, 0x1c | 0x21))
            .collect();
        // A functional query reaches all advertisers of that selector. Do
        // not initiate one unless a single ECU supports both relevant PIDs.
        let scales: Vec<_> = SCALE_PIDS
            .into_iter()
            .filter(|&(selector, signal)| {
                self.expected(signal)
                    .any(|src| self.eligible(src, selector))
            })
            .map(|(selector, _)| selector)
            .collect();
        let rounds = if self.plan == Plan::Stream {
            (MAX_READS - 2 * scales.len())
                .checked_div(data.len())
                .ok_or("No supported 29-bit telemetry PIDs")?
        } else {
            1
        };
        let mut plan = scales.clone();
        plan.extend(data.repeat(rounds));
        plan.extend(scales.into_iter().rev());
        plan.extend(BASES.into_iter().rev().filter(active));
        Ok(plan)
    }

    fn eligible(&self, source: u8, pid: u8) -> bool {
        if pid == 0 {
            return self.masks[0].is_empty() || self.masks[0].contains_key(&source);
        }
        // PID 20 is advertised by the final bit of 00. Likewise for 40
        // in 20. A continuation bit at 40 never adds a request for 60.
        let range = usize::from((pid - 1) / 32);
        self.masks[range]
            .get(&source)
            .is_some_and(|&mask| supports(mask, pid - BASES[range]))
    }

    fn expected(&self, pid: u8) -> impl Iterator<Item = u8> + '_ {
        self.masks[0]
            .keys()
            .copied()
            .filter(move |&src| self.eligible(src, pid))
    }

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
        if id & !0xff != RESPONSE || matches!(source, 0xf1 | 0xff) {
            return Err(format!("Unexpected 29-bit OBD source {id:08X}"));
        }
        if self.last_time.is_some_and(|last| {
            time < last || (time == last && self.seen.is_empty() && self.refusals.is_empty())
        }) {
            return Err("Repeated or reversed 29-bit OBD adapter time".into());
        }
        let first = *self.first_time.get_or_insert(time);
        if self.plan == Plan::Stream
            && Duration::from_micros((time - first).into()) >= RECORDING_BUDGET
        {
            return Err("29-bit telemetry adapter time exceeded the recording limit".into());
        }
        self.last_time = Some(time);
        if self.seen.len() + self.refusals.len() >= MAX_SOURCES
            || self.seen.contains_key(&source)
            || self.refusals.contains_key(&source)
        {
            return Err(format!(
                "Duplicate or excessive 29-bit OBD responder {id:08X}"
            ));
        }
        // Keep listening to other responders until this window ends. No
        // negative response can authorize a follow-up read or sample.
        if let [3, 0x7f, 1, code, ..] = frame {
            self.refusals.insert(source, *code);
            return Ok(());
        }
        let length = match pid {
            0 | 1 | 0x20 | 0x40 | 0x41 | 0x4f | 0x50 => 6,
            0x0c | 0x10 | 0x21 | 0x23 | 0x31 | 0x42 | 0x4d | 0x4e | 0x59 => 4,
            0x04 | 0x05 | 0x0b | 0x0d | 0x0f | 0x1c | 0x30 | 0x33 => 3,
            _ => return Err(format!("Unexpected 29-bit OBD PID {pid:02X}")),
        };
        // Single frame only. The contents of unused CAN bytes are undefined.
        if frame[..3] != [length, 0x41, pid] {
            return Err(format!(
                "{id:08X} · invalid single-frame reply for PID {pid:02X}"
            ));
        }
        if !self.eligible(source, pid) {
            return Err(format!("{id:08X} did not advertise PID {pid:02X}"));
        }
        if self.plan == Plan::Readiness && !BASES.contains(&pid) {
            self.readiness
                .entry(source)
                .or_default()
                .record(pid, &frame[3..=usize::from(length)])?;
        }
        let mask = if matches!(pid, 0x4f | 0x50) {
            if pid == 0x50 && frame[4..7] != [0; 3] {
                return Err(format!("{id:08X} · nonzero reserved bytes in PID 50"));
            }
            u32::from_be_bytes(frame[3..7].try_into().unwrap())
        } else if BASES.contains(&pid) {
            let bits = u32::from_be_bytes(frame[3..7].try_into().unwrap());
            // A continuation response must support at least one PID in
            // this range, which can itself be the next continuation bit.
            if pid != 0 && bits == 0 {
                return Err(format!("{id:08X} · empty PID {pid:02X} continuation mask"));
            }
            bits
        } else {
            // Only the source key matters for a data response.
            0
        };
        self.seen.insert(source, mask);
        Ok(())
    }

    fn finish(&mut self, pid: u8) -> Result<(), String> {
        self.pid = None;
        if !self.refusals.is_empty() {
            return Err(self
                .refusals
                .iter()
                .map(|(src, code)| {
                    format!("18DAF1{src:02X} · PID {pid:02X} · negative response {code:02X}")
                })
                .collect::<Vec<_>>()
                .join(" · "));
        }
        let seen = std::mem::take(&mut self.seen);
        if seen.is_empty() {
            return Err(format!("No 29-bit OBD reply for PID {pid:02X}"));
        }
        if let Some(src) = self.expected(pid).find(|src| !seen.contains_key(src)) {
            return Err(format!(
                "Missing advertised PID {pid:02X} from 18DAF1{src:02X}"
            ));
        }
        if matches!(pid, 0x4f | 0x50) {
            let saved = if pid == 0x4f {
                &mut self.scales.pressure
            } else {
                &mut self.scales.airflow
            };
            if saved.is_empty() {
                *saved = seen;
            } else if seen != *saved {
                return Err(format!("29-bit OBD PID {pid:02X} scale changed"));
            }
        } else if let Some(range) = BASES.iter().position(|&base| base == pid) {
            let saved = &mut self.masks[range];
            if saved.is_empty() {
                *saved = seen;
            } else if seen != *saved {
                return Err("29-bit OBD response addresses or PID masks changed".into());
            }
        }
        Ok(())
    }
}

impl<T: Pipe> Link<'_, T> {
    fn obd29_window(&mut self, pid: u8, control: &Job<'_>) -> Result<(), String> {
        control.check()?;
        self.power()?;
        control.check()?;
        let start = self.log.len();
        if let Job::Snapshot(c) | Job::Readiness(c) = control {
            c.step.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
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
        if BASES.contains(&pid) {
            for (src, mask) in &guard.seen {
                writeln!(
                    self.journal,
                    "18DAF1{src:02X} · PID {pid:02X} mask {mask:08X}"
                )
                .unwrap();
            }
        }
        let count = guard.seen.len();
        guard.finish(pid)?;
        control.check()?;
        if let Job::Stream(c, _) = control
            && PIDS.contains(&pid)
        {
            let samples = self.log[start..]
                .lines()
                .map(|line| crate::capture::telemetry29_sample(line, &guard.scales))
                .collect::<Option<Vec<_>>>()
                .filter(|v| v.len() == count)
                .ok_or("Incomplete 29-bit telemetry sample window")?;
            c.publish(samples);
        }
        Ok(())
    }

    pub(super) fn read_obd29(&mut self, control: Job<'_>) -> Result<(), String> {
        control.check()?;
        self.obd29 = Some(Guard {
            plan: match control {
                Job::Snapshot(_) => Plan::Snapshot,
                Job::Stream(..) => Plan::Stream,
                Job::Readiness(_) => Plan::Readiness,
            },
            ..Default::default()
        });
        self.start_raw(Bus::Hs29, false)?;
        // Unlike physical UDS, one response window can hold several sources.
        // Guard::check enforces their address family and response boundaries.
        self.discovering = false;
        let mut filter = Bus::Hs29.filter(None);
        filter[8..12].copy_from_slice(&MASK.to_be_bytes());
        filter[12..].copy_from_slice(&RESPONSE.to_be_bytes());
        control.check()?;
        self.add_filter(CAN, &filter)?;
        self.obd29_window(0, &control)?;
        let masks = &self.obd29.as_ref().unwrap().masks[0];
        let sources = masks.len();
        let check_scales = !matches!(control, Job::Readiness(_))
            && masks
                .values()
                .any(|&m| supports(m, 32) && (supports(m, 11) || supports(m, 16)));
        for pid in BASES.into_iter().skip(1) {
            if self.obd29.as_ref().unwrap().expected(pid).next().is_some() {
                self.obd29_window(pid, &control)?;
            }
        }
        let plan = self.obd29.as_ref().unwrap().remaining()?;
        if check_scales {
            if plan.contains(&0x4f) || plan.contains(&0x50) {
                writeln!(self.journal, "Checking advertised MAP and MAF scales per address. Live readings are provisional until rechecked.").unwrap();
            } else {
                writeln!(
                    self.journal,
                    "MAP and MAF use default scales. No applicable override advertised."
                )
                .unwrap();
            }
        }
        let mut count = 0;
        for pid in plan {
            self.obd29_window(pid, &control)?;
            count += usize::from(PIDS.contains(&pid) || READINESS.contains(&pid));
        }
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

fn replay(log: &str, plan: Plan) -> Option<Guard> {
    if log.len() > 16_384 {
        return None;
    }
    let max_data = if plan == Plan::Stream {
        MAX_READS
    } else {
        PIDS.len() + 2 * SCALE_PIDS.len()
    };
    let max_rows = MAX_SOURCES * (max_data + 2 * BASES.len());
    let (header, raw) = log.strip_suffix('\n')?.split_once('\n')?;
    let clean = crate::ScanOutcome {
        operation: match plan {
            Plan::Snapshot => "obd29",
            Plan::Stream => "telemetry29",
            Plan::Readiness => "readiness29",
        }
        .into(),
        ..Default::default()
    };
    if header.strip_prefix("# rr-scan-v1 ")? != serde_json::to_string(&clean).ok()? {
        return None;
    }
    let rows = raw
        .split('\n')
        .take(max_rows + 1)
        .map(row)
        .collect::<Option<Vec<_>>>()?;
    if !(2..=max_rows).contains(&rows.len()) {
        return None;
    }
    let initial = rows.iter().take_while(|r| r.frame[2] == 0).count();
    // If the log contains only PID 00, split the adjacent discovery and
    // recheck windows. Other repeated ranges use the preceding mask count.
    let first = if initial == rows.len() {
        initial / 2
    } else {
        initial
    };
    if !(1..=MAX_SOURCES).contains(&first) {
        return None;
    }
    let mut guard = Guard {
        plan,
        ..Default::default()
    };
    for r in &rows[..first] {
        guard.frame(0, r.id, r.time, &r.frame).ok()?;
    }
    guard.finish(0).ok()?;
    let mut rest = &rows[first..];
    let mut replay = |guard: &mut Guard, pid| {
        let n = guard.expected(pid).count();
        if n == 0 {
            return Some(());
        }
        let (window, tail) = rest.split_at_checked(n)?;
        for r in window {
            guard.frame(pid, r.id, r.time, &r.frame).ok()?;
        }
        guard.finish(pid).ok()?;
        rest = tail;
        Some(())
    };
    for pid in BASES.into_iter().skip(1) {
        replay(&mut guard, pid)?;
    }
    for pid in guard.remaining().ok()? {
        replay(&mut guard, pid)?;
    }
    rest.is_empty().then_some(guard)
}

pub(crate) fn verified_scales(log: &str, stream: bool) -> Option<Scales> {
    Some(replay(log, if stream { Plan::Stream } else { Plan::Snapshot })?.scales)
}

pub(crate) fn readiness_sources(log: &str) -> Option<Vec<crate::ReadinessSource>> {
    let mut guard = replay(log, Plan::Readiness)?;
    Some(
        guard.masks[0]
            .keys()
            .map(|src| {
                guard
                    .readiness
                    .remove(src)
                    .unwrap_or_default()
                    .describe(*src)
            })
            .collect(),
    )
}

#[uniffi::export]
pub fn readiness29_log(log: String) -> bool {
    replay(&log, Plan::Readiness).is_some()
}

#[uniffi::export]
pub fn emissions_log(log: String) -> bool {
    verified_scales(&log, false).is_some()
}

#[uniffi::export]
pub fn telemetry29_log(log: String) -> bool {
    verified_scales(&log, true).is_some()
}
