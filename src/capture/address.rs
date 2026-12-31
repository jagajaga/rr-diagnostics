//! Reconstruct one fixed address scan. Absent replies are inferred only
//! when the sequence and the journal's skip and timeout counts agree.
//! This checks internal consistency. A file cannot prove vehicle identity.
use super::{Analysis, Packet, analyze, archive::valid_faults, parse};
use std::iter::Peekable;
use std::slice::Iter;

#[derive(Debug, serde::Serialize, uniffi::Record)]
pub struct AddressResult {
    pub source: String,
    /// Route label only, even when no module can be identified.
    pub module: String,
    pub identity: String,
    pub vin_nrc: Option<u8>,
    pub fault_response: String,
    pub fault_nrc: Option<u8>,
    pub records: Option<u32>,
}

#[uniffi::export]
pub fn address_log(log: String) -> bool {
    log.len() <= 8 * 1024 * 1024 && !analyze(log).address_results.is_empty()
}

#[derive(Clone, Copy)]
enum Reply<'a> {
    Silent,
    Refused(u8),
    Positive(&'a [u8]),
}

struct Windows<'a> {
    packets: Peekable<Iter<'a, Packet>>,
    silent: usize,
}
impl<'a> Windows<'a> {
    // A reply belongs to exactly one window in the fixed request order.
    // Once pending, changing address/service or ending the file is a failure.
    fn take(&mut self, source: &str, sid: u8) -> Option<Reply<'a>> {
        let mut pending = false;
        while let Some(p) = self.packets.peek().filter(|p| p.source == source) {
            match p.bytes.as_slice() {
                [0x7f, s, 0x78] if *s == sid => {
                    pending = true;
                    self.packets.next();
                }
                [0x7f, s, nrc] if *s == sid => {
                    if *nrc == 0 {
                        return None;
                    }
                    self.packets.next();
                    return Some(Reply::Refused(*nrc));
                }
                [s, ..] if *s == sid + 0x40 => {
                    return Some(Reply::Positive(&self.packets.next()?.bytes));
                }
                _ => break,
            }
        }
        self.silent += 1;
        (!pending).then_some(Reply::Silent)
    }
}

fn reconstruct(log: &str, a: &Analysis) -> Option<Vec<AddressResult>> {
    let meta = a.scan_outcome.as_ref()?;
    if log.len() > 8 * 1024 * 1024
        || a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || a.sequence_gaps != 0
        || meta.incomplete
        || meta.cleanup_uncertain
        || meta.operator_stop
        || !meta.routes_not_reached.is_empty()
    {
        return None;
    }
    let [vin] = a.vins.as_slice() else {
        return None;
    };
    let profile = crate::identify(vin.clone())?;
    let year = profile.year;
    let routes = crate::survey_routes(year);
    let [pbm, pcm, ..] = routes.as_slice() else {
        return None;
    };
    // The hardware driver waits for the entire reply before sending another
    // request. Reject spliced logs that interleave two ISO-TP conversations.
    let mut last_time = 0.;
    let mut active = None;
    for (i, line) in log.lines().skip(1).enumerate() {
        let (time, source, frame) = parse(line)?;
        if i >= 50000 || time < last_time {
            return None;
        }
        last_time = time;
        match frame[0] >> 4 {
            0 if active.is_none() => {}
            1 if active.is_none() => {
                let size = usize::from(frame[0] & 15) * 256 + usize::from(*frame.get(1)?);
                active = Some((source, size.checked_sub(6)?));
            }
            2 => {
                let (expected, remaining) = active.take()?;
                if source != expected {
                    return None;
                }
                if remaining > 7 {
                    active = Some((expected, remaining - 7));
                }
            }
            _ => return None,
        }
    }
    if active.is_some() {
        return None;
    }
    let mut windows = Windows {
        packets: a.packets.iter().peekable(),
        silent: 0,
    };
    let opening = [
        windows.take(&pbm.source, 0x22)?,
        windows.take(&pcm.source, 0x22)?,
    ];
    let alternate = !opening.iter().any(|r| matches!(r, Reply::Positive(_)));
    let mut anchors = Vec::new();
    if alternate {
        if year != 2008
            || profile.engine != "3.6 TDV8"
            || !opening
                .iter()
                .all(|r| matches!(r, Reply::Silent | Reply::Refused(0x21)))
        {
            return None;
        }
        for source in ["hs0 18DAF160", "hs0 18DAF12B"] {
            let Reply::Positive(data) = windows.take(source, 0x22)? else {
                return None;
            };
            if data.strip_prefix(&[0x62, 0xf1, 0x90])? != vin.as_bytes() {
                return None;
            }
            anchors.push((source, Reply::Positive(data)));
        }
    }
    let mut skipped = meta.survey_fault_reads_skipped.iter();
    let mut results = Vec::with_capacity(routes.len());
    for (i, r) in routes.into_iter().enumerate() {
        let local = match opening.get(i) {
            Some(&reply) => reply,
            None => match anchors.iter().find(|(source, _)| *source == r.source) {
                Some((_, reply)) => *reply,
                None => windows.take(&r.source, 0x22)?,
            },
        };
        let identity = match local {
            Reply::Positive(data) if data.strip_prefix(&[0x62, 0xf1, 0x90])? == vin.as_bytes() => {
                "matched"
            }
            Reply::Positive(data)
                if year == 2008
                    && profile.engine == "3.6 TDV8"
                    && r.source == "hs0 18DAF170"
                    && super::partial_lighting_vin(data) =>
            {
                "partial"
            }
            Reply::Positive(data)
                if year == 2008
                    && profile.engine == "3.6 TDV8"
                    && r.source == "hs0 18DAF119"
                    && super::blank_transfer_vin(data) =>
            {
                "blank"
            }
            Reply::Positive(_) => return None,
            Reply::Silent => "silent",
            Reply::Refused(_) => "refused",
        };
        let vin_nrc = if let Reply::Refused(nrc) = local {
            Some(nrc)
        } else {
            None
        };
        let (state, count, fault_nrc) = if vin_nrc.is_some_and(|nrc| !matches!(nrc, 0x11 | 0x31)) {
            if skipped.next() != Some(&r.source) {
                return None;
            }
            ("skipped", None, None)
        } else {
            match windows.take(&r.source, 0x19)? {
                Reply::Silent => ("silent", None, None),
                Reply::Refused(nrc) => ("refused", None, Some(nrc)),
                Reply::Positive(data) => {
                    if !valid_faults(data) && !pcm_records(year, &profile.engine, &r.source, data) {
                        return None;
                    }
                    let count = (data.len() - 3) / 4;
                    (
                        if count == 0 { "empty" } else { "records" },
                        Some(count as u32),
                        None,
                    )
                }
            }
        };
        results.push(AddressResult {
            source: r.source,
            module: r.module,
            identity: identity.into(),
            vin_nrc,
            fault_nrc,
            fault_response: state.into(),
            records: count,
        });
    }
    if windows.packets.next().is_some()
        || skipped.next().is_some()
        || windows.silent != usize::from(meta.unanswered_windows)
    {
        return None;
    }
    Some(results)
}

// The PCM can report zero identifiers and more than one status for a code.
// Retain the original packet. This does not grant archive or snapshot reads.
pub(crate) fn pcm_records(year: u16, engine: &str, source: &str, data: &[u8]) -> bool {
    let [0x59, 2, 0xff, rows @ ..] = data else {
        return false;
    };
    year == 2008
        && engine == "3.6 TDV8"
        && source == "hs0 18DAF110"
        && !rows.is_empty()
        && rows.len() % 4 == 0
        && rows.chunks_exact(4).all(|r| r[3] & 0xaf != 0)
}
pub(super) fn summarize(log: &str, a: &mut Analysis) {
    if !a
        .scan_outcome
        .as_ref()
        .is_some_and(|s| s.operation == "address")
    {
        return;
    }
    if let Some(rows) = reconstruct(log, a) {
        a.address_results = rows;
    } else {
        a.events.push("Address scan unconfirmed. Keep individual responses separate and check the adapter journal.".into());
    }
}
