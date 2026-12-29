//! Offline hypotheses from both sides of physical CAN conversations.
//! No request builder, vehicle access or route promotion. The services,
//! identifiers and timestamps come exclusively from the open raw recording.
use super::Analysis;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, uniffi::Record, serde::Serialize)]
pub struct ObservedExchange {
    pub bus: String,
    pub request_id: String,
    pub reply_id: String,
    pub service: String,
    pub identifier: String,
    pub control: String,
    pub started: f64,
    pub finished: f64,
    pub outcome: String,
    pub pending: u32,
    pub marker: Option<u32>,
    pub marker_delta: Option<f64>,
    pub calendar_source: Option<String>,
    pub calendar_delta: Option<f64>,
    pub readback: String,
}

const LIMIT: usize = 100;
type Route<'a> = (&'a str, u32, u32);

// For 11-bit traffic use only selected pairs from the L322
// candidate lists and on the named bus. Do not extrapolate a +8 rule.
fn standard() -> HashMap<String, (u32, u32, bool)> {
    // Independent 2010 heater monitor on the 125 kbit/s bus. This pair
    // remains offline only. See docs/recorded-exchanges.md.
    let mut result = HashMap::from([
        ("ms0 733".to_string(), (0x733, 0x73b, true)),
        ("ms0 73B".to_string(), (0x733, 0x73b, false)),
    ]);
    for row in crate::survey_routes(2010)
        .into_iter()
        .chain(crate::media_routes(2010))
        .chain(crate::vin_search_routes())
    {
        let Some((bus, response)) = row.source.split_once(' ') else {
            continue;
        };
        if row.request_id.len() != 3 || response.len() != 3 {
            continue;
        }
        let tx = u32::from_str_radix(&row.request_id, 16).unwrap();
        let rx = u32::from_str_radix(response, 16).unwrap();
        result.insert(format!("{bus} {tx:03X}"), (tx, rx, true));
        result.insert(row.source, (tx, rx, false));
    }
    result
}

fn route<'a>(
    source: &'a str,
    routes: &HashMap<String, (u32, u32, bool)>,
) -> Option<(Route<'a>, bool)> {
    let (bus, id) = source.split_once(' ')?;
    if id.len() == 3 {
        return routes
            .get(source)
            .map(|&(tx, rx, request)| ((bus, tx, rx), request));
    }
    if id.len() != 8 || !id.starts_with("18DA") {
        return None;
    }
    let id = u32::from_str_radix(id, 16).ok()?;
    let (target, sender) = ((id >> 8) as u8, id as u8);
    let (ecu, request) = match (target, sender) {
        (0xf1, ecu) => (ecu, false),
        (ecu, 0xf1) => (ecu, true),
        _ => return None,
    };
    if matches!(ecu, 0xf1 | 0xff) {
        return None;
    }
    Some((
        (
            bus,
            0x18da00f1 | u32::from(ecu) << 8,
            0x18daf100 | u32::from(ecu),
        ),
        request,
    ))
}

struct Segment {
    bytes: Vec<u8>,
    total: usize,
    sequence: u8,
    remaining: usize,
    waits: u8,
}

impl Segment {
    // When remaining is zero, only a flow control from the other endpoint
    // can release a further block. Bound WAIT, and reject reserved STmin.
    fn consume(&mut self, data: &[u8], same: bool) -> Option<bool> {
        if self.remaining == 0 {
            if same {
                return None;
            }
            match data {
                [0x30, size, 0..=0x7f | 0xf1..=0xf9, ..] => {
                    self.remaining = if *size == 0 {
                        usize::MAX
                    } else {
                        usize::from(*size)
                    };
                    self.waits = 0;
                }
                [0x31, _, _, ..] if self.waits < 3 => self.waits += 1,
                _ => return None,
            }
            return Some(false);
        }
        let count = (self.total - self.bytes.len()).min(7);
        if !same || data.len() <= count || data[0] != 0x20 | self.sequence {
            return None;
        }
        self.bytes.extend_from_slice(&data[1..=count]);
        self.sequence = (self.sequence + 1) & 15;
        self.remaining -= 1;
        Some(self.bytes.len() == self.total)
    }
}

// Do not lose a marked operation just because a scan began with many
// unrelated reads. Use the same ranking for both reporting limits.
type Rank = (bool, bool, u32);
type Key = (Rank, usize);
fn rank(read: bool, marker: Option<f64>, calendar: Option<f64>) -> Rank {
    let distance = marker
        .into_iter()
        .chain(calendar)
        .map(f64::abs)
        .min_by(f64::total_cmp);
    (
        distance.is_none(),
        read,
        (distance.unwrap_or(0.) * 1_000_000.).round() as u32,
    )
}

impl Analysis {
    pub(crate) fn selected_exchanges(&self) -> Vec<&ObservedExchange> {
        let mut choices: Vec<_> = self.exchanges.iter().enumerate().collect();
        choices.sort_by_key(|(_, r)| rank(r.service == "22", r.marker_delta, r.calendar_delta));
        choices.truncate(20);
        choices.sort_by_key(|(i, _)| *i);
        choices.into_iter().map(|(_, r)| r).collect()
    }
}

struct Write {
    order: Key,
    finished: f64,
    id: u16,
    value: Vec<u8>,
}

struct Transaction {
    order: usize,
    start: f64,
    last: f64,
    request: Vec<u8>,
    segment: Option<Segment>,
    pending: u32,
}
impl Transaction {
    fn new(index: usize, time: f64) -> Self {
        Self {
            order: index,
            start: time,
            last: time,
            request: vec![],
            segment: None,
            pending: 0,
        }
    }

    fn expired(&self, time: f64) -> bool {
        let window = if self.segment.is_some() {
            1.0
        } else if self.pending > 0 {
            5.0
        } else {
            2.0
        };
        time - self.last > window || time - self.start > 20.
    }

    // Some(None) means in progress. A malformed or out-of-order frame
    // invalidates this entire transaction, including any proposed readback.
    fn feed(&mut self, time: f64, request: bool, data: &[u8]) -> Option<Option<Vec<u8>>> {
        let sending = self.request.is_empty();
        self.last = time;
        let message = if let Some(segment) = self.segment.as_mut() {
            if !segment.consume(data, sending == request)? {
                return Some(None);
            }
            self.segment.take()?.bytes
        } else {
            if request != sending {
                return None;
            }
            match data {
                [len @ 1..=7, body @ ..] => body.get(..usize::from(*len))?.to_vec(),
                [hi @ 0x10..=0x1f, lo, rest @ ..] if rest.len() == 6 => {
                    let total = usize::from(*hi & 15) * 256 + usize::from(*lo);
                    if total < 8 {
                        return None;
                    }
                    self.segment = Some(Segment {
                        bytes: rest.to_vec(),
                        total,
                        sequence: 1,
                        remaining: 0,
                        waits: 0,
                    });
                    return Some(None);
                }
                _ => return None,
            }
        };
        if sending {
            match message.as_slice() {
                [0x22, _, _]
                | [0x2e, _, _, _, ..]
                | [0x2f, _, _, 0..=2, ..]
                | [0x2f, _, _, 3, _, ..]
                | [0x31, 1..=2, _, _, ..]
                | [0x31, 3, _, _] => (),
                _ => return None,
            }
            self.request = message;
            return Some(None);
        }
        if message == [0x7f, self.request[0], 0x78] {
            if self.pending >= 4 {
                return None;
            }
            self.pending += 1;
            return Some(None);
        }
        Some(Some(message))
    }

    fn detail(&self, response: &[u8]) -> Option<(u16, Option<u8>, Option<u8>)> {
        let r = &self.request;
        let (id, control) = match r[0] {
            0x31 => (u16::from_be_bytes([r[2], r[3]]), Some(r[1])),
            0x2f => (u16::from_be_bytes([r[1], r[2]]), Some(r[3])),
            _ => (u16::from_be_bytes([r[1], r[2]]), None),
        };
        match response {
            [0x7f, sid, code] if *sid == r[0] && !matches!(*code, 0 | 0x78) => {
                Some((id, control, Some(*code)))
            }
            [0x62, _, _, _, ..] if r[0] == 0x22 && response[1..3] == r[1..3] => {
                Some((id, control, None))
            }
            [0x6e, _, _] if r[0] == 0x2e && response[1..3] == r[1..3] => Some((id, control, None)),
            [0x6f, _, _, _, _, ..] if r[0] == 0x2f && response[1..4] == r[1..4] => {
                Some((id, control, None))
            }
            [0x71, _, _, _, ..]
                if r[0] == 0x31
                    && response[1..4] == r[1..4]
                    && (r[1] != 3 || response.len() > 4) =>
            {
                Some((id, control, None))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct Channel {
    active: Option<Transaction>,
    write: Option<Write>,
}

#[derive(Default)]
struct Results {
    count: u32,
    rows: BTreeMap<Key, ObservedExchange>,
}

impl Channel {
    fn frame(
        &mut self,
        index: usize,
        packet: &super::Packet,
        route: Route<'_>,
        request: bool,
        results: &mut Results,
        a: &Analysis,
    ) {
        let time = packet.time;
        let mut active = match self.active.take() {
            Some(t) if !t.expired(time) => t,
            None if request => Transaction::new(index, time),
            Some(_) if request => {
                // Even an unanswered intervening request breaks adjacency.
                self.write = None;
                Transaction::new(index, time)
            }
            _ => {
                self.write = None;
                return;
            }
        };
        let Some(message) = active.feed(time, request, &packet.bytes) else {
            self.write = None;
            return;
        };
        let Some(response) = message else {
            self.active = Some(active);
            return;
        };
        let previous = self.write.take();
        let Some((id, control, negative)) = active.detail(&response) else {
            return;
        };
        let service = active.request[0];
        if service == 0x22
            && negative.is_none()
            && let Some(w) = previous
            && w.id == id
            && time - w.finished <= 5.
            && let Some(row) = results.rows.get_mut(&w.order)
        {
            row.readback = if w.value == response[3..] {
                "Matched"
            } else {
                "Different"
            }
            .into();
        }
        results.count += 1;
        let marker = a
            .markers
            .iter()
            .filter(|m| (active.start - m.time).abs() <= 2.)
            .min_by(|x, y| {
                (active.start - x.time)
                    .abs()
                    .total_cmp(&(active.start - y.time).abs())
            });
        let step = a
            .calendar_steps
            .iter()
            .filter(|s| (time - s.time).abs() <= 2.)
            .min_by(|x, y| (time - x.time).abs().total_cmp(&(time - y.time).abs()));
        let marker_delta = marker.map(|m| active.start - m.time);
        let calendar_delta = step.map(|s| s.time - time);
        let key = (
            rank(service == 0x22, marker_delta, calendar_delta),
            active.order,
        );
        if results.rows.len() == LIMIT {
            if key > *results.rows.last_key_value().unwrap().0 {
                return;
            }
            results.rows.pop_last();
        }
        if service == 0x2e && negative.is_none() {
            self.write = Some(Write {
                order: key,
                finished: time,
                id,
                value: active.request[3..].to_vec(),
            });
        }
        let (bus, tx, rx) = route;
        results.rows.insert(
            key,
            ObservedExchange {
                bus: bus.to_owned(),
                request_id: format!("{tx:03X}"),
                reply_id: format!("{rx:03X}"),
                service: format!("{service:02X}"),
                identifier: format!("{id:04X}"),
                control: control.map_or_else(String::new, |v| format!("{v:02X}")),
                started: active.start,
                finished: time,
                outcome: negative
                    .map_or_else(|| "Positive".into(), |v| format!("Negative {v:02X}")),
                pending: active.pending,
                marker: marker.map(|m| m.number),
                marker_delta,
                calendar_source: step.map(|s| s.source.clone()),
                calendar_delta,
                readback: String::new(),
            },
        );
    }
}

pub(super) fn detect(a: &mut Analysis) {
    if a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || a.sequence_gaps != 0
        || a.packets.windows(2).any(|p| p[0].time > p[1].time)
    {
        return;
    }
    let routes = standard();
    let mut channels = HashMap::<Route<'_>, Channel>::new();
    let mut results = Results::default();
    for (index, p) in a.packets.iter().enumerate() {
        let Some((r, request)) = route(&p.source, &routes) else {
            continue;
        };
        if channels.len() >= 1024 && !channels.contains_key(&r) {
            return;
        }
        channels
            .entry(r)
            .or_default()
            .frame(index, p, r, request, &mut results, a);
    }
    a.exchange_count = results.count;
    let mut selected: Vec<_> = results.rows.into_iter().collect();
    selected.sort_by_key(|((_, i), _)| *i);
    a.exchanges = selected.into_iter().map(|(_, row)| row).collect();
}

#[cfg(test)]
mod tests;
