//! Recheck a bounded Mode 01 recording before a dedicated MCP grant.
//! Window masks keep consecutive polls of a single PID unambiguous. Neither
//! the header nor a valid response sequence authenticates the vehicle.
use super::{analyze, parse};
use crate::wire::monitor::{MAX_READS, Poll, SOURCES, allowed};

// One support bitmap window and 36 Mode 01 polls, each with at most two responses.
pub(crate) const TELEMETRY_LIMIT: usize = 8192;

#[derive(Debug, serde::Serialize, uniffi::Record)]
pub struct TelemetrySource {
    pub source: String,
    pub mask: String,
    pub mask20: Option<String>,
    pub mask40: Option<String>,
    pub scale4f: Option<String>,
    pub scale50: Option<String>,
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

// Validate the entire sequence before decoding any scaled samples. A failed
// closing recheck must not leave the original default values in charts or MCP.
pub(super) fn verify(log: &str, meta: &super::ScanOutcome) -> Option<(Poll, Vec<TelemetrySource>)> {
    if log.len() > TELEMETRY_LIMIT
        || meta.incomplete
        || meta.cleanup_uncertain
        || meta.obd_windows.len() != MAX_READS + 1
    {
        return None;
    }
    let mut poll = Poll::default();
    let mut lines = log.lines().skip(1);
    let mut missed = [0u8; 2];
    let mut counts = [(0, 0); 2];
    for &expected in &meta.obd_windows {
        let pid = poll.next()?;
        let mut packets = vec![];
        for _ in 0..expected.count_ones() {
            let (time, source, frame) = parse(lines.next()?)?;
            let &len = frame.first()?;
            if !matches!(len, 3 | 4 | 6) {
                return None;
            }
            let bytes = frame.get(1..=usize::from(len))?.to_vec();
            packets.push(super::Packet {
                source,
                time,
                bytes,
                description: None,
            });
        }
        let seen = poll.accept(&packets).ok()?;
        if expected != seen {
            return None;
        }
        for (i, (requested, answered)) in counts.iter_mut().enumerate() {
            let present = seen & (1 << i) != 0;
            missed[i] += u8::from(!present);
            if (1..=16).contains(&pid) && poll.advertises(i, pid) {
                *requested += 1;
                *answered += u32::from(present);
            }
        }
    }
    if poll.next().is_some()
        || lines.next().is_some()
        || missed != [meta.missing_primary, meta.missing_secondary]
    {
        return None;
    }
    let sources = SOURCES
        .iter()
        .enumerate()
        .filter_map(|(i, &source)| {
            let mask = poll.word(i, 0)?;
            let word = |pid| poll.word(i, pid).map(|w| format!("{w:08X}"));
            let (requested, answered) = counts[i];
            Some(TelemetrySource {
                source: source.to_string(),
                mask: format!("{mask:08X}"),
                mask20: word(0x20),
                mask40: word(0x40),
                scale4f: word(0x4f),
                scale50: word(0x50),
                advertised_pids: allowed(mask)
                    .iter()
                    .map(|pid| format!("{pid:02X}"))
                    .collect(),
                requested,
                answered,
                missing: requested - answered,
            })
        })
        .collect();
    Some((poll, sources))
}
