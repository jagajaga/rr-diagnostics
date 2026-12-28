//! Recheck a bounded Mode 01 recording before a dedicated MCP grant.
//! Window masks keep consecutive polls of a single PID unambiguous. Neither
//! the header nor a valid response sequence authenticates the vehicle.
use super::{Analysis, analyze, parse};
use crate::wire::monitor::{MAX_READS, allowed, supports};
use std::collections::BTreeMap;

// One support bitmap window and 36 Mode 01 polls, each with at most two responses.
pub(crate) const TELEMETRY_LIMIT: usize = 8192;
const SOURCES: [&str; 2] = ["hs0 7E8", "hs0 7E9"];

#[derive(Debug, serde::Serialize, uniffi::Record)]
pub struct TelemetrySource {
    pub source: String,
    pub mask: String,
    pub advertised_pids: Vec<String>,
    pub requested: u32,
    pub answered: u32,
    pub missing: u32,
}

// Store only responder bits from the native journal. Never include port
// names, adapter text or arbitrary journal strings in the recording.
pub(super) fn journal_windows(note: &str) -> Vec<u8> {
    let mut windows = Vec::new();
    for row in note.lines().filter(|s| s.starts_with("7DF [01, ")) {
        if windows.len() > MAX_READS {
            return Vec::new();
        }
        let sources = match row.split_once("] · ").map(|(_, s)| s) {
            Some("7E8 answered · 7E9 no decoded reply") => 1,
            Some("7E8 no decoded reply · 7E9 answered") => 2,
            Some("7E8 answered · 7E9 answered") => 3,
            _ => return Vec::new(),
        };
        windows.push(sources);
    }
    windows
}

#[uniffi::export]
pub fn telemetry_log(log: String) -> bool {
    log.len() <= TELEMETRY_LIMIT && !analyze(log).telemetry_sources.is_empty()
}

pub(super) fn summarize(log: &str, a: &mut Analysis) {
    if !a
        .scan_outcome
        .as_ref()
        .is_some_and(|m| m.operation == "monitor")
    {
        return;
    }
    if let Some(sources) = verify(log, a) {
        a.telemetry_sources = sources;
    } else {
        a.events.push(
            "OBD telemetry sequence unconfirmed. Treat individual responses as unverified.".into(),
        );
    }
}

fn verify(log: &str, a: &Analysis) -> Option<Vec<TelemetrySource>> {
    let meta = a.scan_outcome.as_ref()?;
    if log.len() > TELEMETRY_LIMIT
        || meta.incomplete
        || meta.cleanup_uncertain
        || a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || meta.obd_windows.len() != MAX_READS + 1
        || log.lines().count() != a.packets.len() + 1
    {
        return None;
    }
    // Require one classic CAN single frame per packet. Multi-frame data,
    // unrelated logs and embedded comments are outside this approval.
    for row in log.lines().skip(1) {
        let (_, _, b) = parse(row)?;
        if !matches!(b.as_slice(), [3 | 4 | 6, 0x41, ..]) {
            return None;
        }
    }
    let mut packets = a.packets.iter();
    let mut masks = BTreeMap::new();
    let mut plan = vec![];
    let mut last = None;
    let mut missed = [0u8; 2];
    let mut sources = BTreeMap::new();
    let mut total_samples = 0;
    for (index, &expected) in meta.obd_windows.iter().enumerate() {
        let pid = if index == 0 {
            0
        } else {
            plan[(index - 1) % plan.len()]
        };
        let mut seen = 0u8;
        let mut window_end = last;
        for _ in 0..expected.count_ones() {
            let p = packets.next()?;
            let i = SOURCES.iter().position(|&s| s == p.source)?;
            let bit = 1u8 << i;
            if seen & bit != 0
                || expected & bit == 0
                || p.description.is_none()
                || !p.bytes.starts_with(&[0x41, pid])
                || last.is_some_and(|previous| p.time <= previous)
                || window_end.is_some_and(|t| p.time < t)
            {
                return None;
            }
            seen |= bit;
            window_end = Some(p.time);
            if index == 0 {
                let mask = u32::from_be_bytes(p.bytes[2..].try_into().ok()?);
                masks.insert(i, mask);
                sources.insert(
                    i,
                    TelemetrySource {
                        source: p.source.clone(),
                        mask: format!("{mask:08X}"),
                        advertised_pids: allowed(mask)
                            .iter()
                            .map(|pid| format!("{pid:02X}"))
                            .collect(),
                        requested: 0,
                        answered: 0,
                        missing: 0,
                    },
                );
            } else {
                if !supports(*masks.get(&i)?, pid) {
                    return None;
                }
                sources.get_mut(&i)?.answered += 1;
                total_samples += 1;
            }
        }
        last = window_end;
        for (i, count) in missed.iter_mut().enumerate() {
            *count += u8::from(seen & (1 << i) == 0);
        }
        if index == 0 {
            plan = allowed(masks.values().fold(0, |a, b| a | b));
            if plan.is_empty() {
                return None;
            }
        } else {
            for (&i, source) in &mut sources {
                if supports(masks[&i], pid) {
                    source.requested += 1;
                    if seen & (1 << i) == 0 {
                        source.missing += 1;
                    }
                }
            }
        }
    }
    if packets.next().is_some()
        || a.samples.len() != total_samples
        || missed != [meta.missing_primary, meta.missing_secondary]
    {
        return None;
    }
    Some(sources.into_values().collect())
}
