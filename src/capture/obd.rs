//! SAE J1979 service 02, one PID per response. The clocks here are receive
//! times. No current sample or present fault can be inferred from this data.
use super::{Analysis, Reading, dtc, pid};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, serde::Serialize, uniffi::Record)]
pub struct ObdFrame {
    pub time: f64,
    pub source: String,
    pub number: u8,
    pub code: Option<String>,
    pub readings: Vec<Reading>,
    pub verified: bool,
    pub issue: String,
}

enum Reply {
    Mask(u32),
    Trigger([u8; 2]),
    Value(u8, &'static str, f64),
}

fn parse(data: &[u8], source: &str) -> Option<(u8, Reply)> {
    let [0x42, id, number, payload @ ..] = data else {
        return None;
    };
    let (_, address) = source.split_once(' ')?;
    match address.as_bytes() {
        [b'7', b'E', b'8' | b'9' | b'A'..=b'F'] => {}
        [b'1', b'8', b'D', b'A', b'F', b'1', _, _] if !matches!(&address[6..], "F1" | "FF") => {}
        _ => return None,
    }
    let reply = match id {
        0 => Reply::Mask(u32::from_be_bytes(payload.try_into().ok()?)),
        2 => Reply::Trigger(payload.try_into().ok()?),
        _ => {
            let (name, value) = match payload {
                [a] => pid(&[*id, *a])?,
                [a, b] => pid(&[*id, *a, *b])?,
                _ => return None,
            };
            Reply::Value(*id, name, value)
        }
    };
    Some((*number, reply))
}

pub(super) fn describe(data: &[u8], source: &str) -> Option<String> {
    let (number, reply) = parse(data, source)?;
    let detail = match reply {
        Reply::Mask(mask) => format!("PID 01–20 support mask {mask:08X}"),
        Reply::Trigger([0, 0]) => "no stored frame reported".into(),
        Reply::Trigger(code) => format!("trigger reply {}", dtc(&code)),
        Reply::Value(_, name, value) => format!("{name}  {value:.2}"),
    };
    Some(format!("OBD freeze frame {number:02X} · {detail}"))
}

#[derive(Default)]
struct Group {
    mask: Option<u32>,
    first: Option<[u8; 2]>,
    last: Option<[u8; 2]>,
    previous: Option<f64>,
    seen: Vec<u8>,
    issue: Option<&'static str>,
}

impl Group {
    fn add(&mut self, frame: &mut ObdFrame, time: f64, reply: Reply) {
        if self.previous.replace(time).is_some_and(|t| time < t) {
            self.issue = Some("Reply time moved backwards");
        }
        match reply {
            Reply::Mask(mask) => {
                if self.mask.replace(mask).is_some() || self.first.is_some() {
                    self.issue = Some("Repeated or out-of-order PID support mask");
                }
            }
            Reply::Trigger(code) => {
                if self.first.is_none() {
                    frame.time = time;
                    self.first = Some(code);
                } else if self.last.replace(code).is_some() {
                    self.issue = Some("Repeated trigger sequence");
                }
            }
            Reply::Value(id, name, value) => {
                if self.first.is_none() || self.last.is_some() {
                    self.issue = Some("Reading outside trigger replies");
                }
                if self.seen.contains(&id) {
                    self.issue = Some("Duplicate PID in stored readings");
                }
                self.seen.push(id);
                frame.readings.push(Reading {
                    state: None,
                    time,
                    source: frame.source.clone(),
                    signal: name.into(),
                    value,
                });
            }
        }
    }

    fn check(&self, frame: &ObdFrame, tagged: Option<&str>) -> Result<String, &'static str> {
        if let Some(reason) = self.issue {
            return Err(reason);
        }
        let first = self.first.ok_or("Missing trigger reply")?;
        if self.last.is_some_and(|code| code != first) {
            return Err("Trigger changed during collection");
        }
        if first == [0, 0] {
            return Err(if frame.readings.is_empty() {
                "ECU reported no stored frame"
            } else {
                "Readings conflict with an empty trigger"
            });
        }
        if self.last.is_none() {
            return Err("Missing trigger recheck");
        }
        if frame.readings.is_empty() {
            return Err("No stored readings");
        }
        // A saved scan claims a specific read plan. The tag can disqualify a
        // sequence, but can never supply an unobserved reply.
        if let Some(action) = tagged {
            let expected_source = match action {
                "freeze29" => frame.source.starts_with("hs0 18DAF1"),
                _ => matches!(frame.source.as_str(), "hs0 7E8" | "hs0 7E9"),
            };
            if frame.number != 0 || !expected_source {
                return Err("Unexpected frame number or source for this scan");
            }
            let mask = self.mask.ok_or("Missing support mask for this scan")?;
            let expected = crate::wire::freeze::PIDS
                .into_iter()
                .filter(|&id| mask & (1u32 << (32 - id)) != 0);
            if !self.seen.iter().copied().eq(expected) {
                return Err("Stored readings differ from advertised scan order");
            }
        }
        // PID 00 only covers 01–20. A higher-range PID needs its own mask.
        if self.mask.is_some_and(|mask| {
            self.seen
                .iter()
                .copied()
                .chain([2])
                .any(|id| id > 32 || mask & (1u32 << (32 - id)) == 0)
        }) {
            return Err("PID absent from reported support");
        }
        Ok(dtc(&first))
    }
}

// One sequence per bus, responder and frame number. A second sequence on
// the same key is ambiguous in a response-only recording. Keep the values
// available for review without attaching a DTC.
pub(super) fn summarize(a: &mut Analysis) {
    let mut groups = BTreeMap::new();
    let mut refused = BTreeSet::new();
    for p in &a.packets {
        if p.bytes.starts_with(&[0x7f, 2]) {
            refused.insert(&p.source);
            continue;
        }
        let Some((number, reply)) = parse(&p.bytes, &p.source) else {
            continue;
        };
        let key = (&p.source, number);
        if groups.len() >= 256 && !groups.contains_key(&key) {
            a.truncated = true;
            a.events
                .push("Stopped at 256 OBD freeze frame groups".into());
            break;
        }
        let (group, frame) = groups.entry(key).or_insert_with(|| {
            (
                Group::default(),
                ObdFrame {
                    source: p.source.clone(),
                    number,
                    time: p.time,
                    readings: vec![],
                    code: None,
                    verified: false,
                    issue: String::new(),
                },
            )
        });
        if frame.readings.len() >= 16 {
            a.truncated = true;
            a.events.push("Excessive OBD freeze frame readings".into());
            break;
        }
        group.add(frame, p.time, reply);
    }
    let tagged = a
        .scan_outcome
        .as_ref()
        .map(|s| s.operation.as_str())
        .filter(|op| matches!(*op, "freeze" | "freeze29"));
    let incomplete = a.damaged != 0
        || a.skipped != 0
        || a.truncated
        || a.scan_outcome
            .as_ref()
            .is_some_and(|s| s.incomplete || s.operator_stop || s.cleanup_uncertain);
    for ((source, _), (group, mut frame)) in groups {
        if group.first.is_none() && frame.readings.is_empty() {
            continue;
        }
        let result = if incomplete {
            Err("Incomplete, damaged or undecoded log")
        } else if refused.contains(source) {
            Err("Negative response to service 02")
        } else {
            group.check(&frame, tagged)
        };
        match result {
            Ok(code) => {
                frame.code = Some(code);
                frame.verified = true;
            }
            Err(reason) => frame.issue = reason.into(),
        }
        a.obd_frames.push(frame);
    }
}
