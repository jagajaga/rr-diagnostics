//! Offline, common-clock observations of the two separate wires.
//! These logs never qualify as a reference to run a bench operation.
use super::{Analysis, Packet, ds2, ibus};
use std::collections::BTreeSet;

pub(super) const HEADER: &str = "seconds,channel,frame";
struct Pending {
    index: usize,
    start: f64,
    request: Vec<u8>,
    frames: usize,
}
fn row(line: &str) -> Option<(f64, &str, &str)> {
    let mut fields = line.split(',');
    let t = fields.next()?.parse::<f64>().ok()?;
    let channel = fields.next()?;
    let data = fields.next()?;
    (fields.next().is_none()
        && (0.0..1e11).contains(&t)
        && data.len() <= 514
        && data.bytes().all(|c| c.is_ascii_hexdigit()))
    .then_some((t, channel, data))
}
pub(super) fn read(log: &str) -> Analysis {
    let mut a = Analysis::default();
    let mut sources = BTreeSet::new();
    let mut pending: Option<Pending> = None;
    let mut previous = 0.;
    let mut windows = vec![];
    let mut spans = vec![];
    for (i, line) in log.lines().enumerate().skip(1) {
        if i >= 100000 {
            a.truncated = true;
            break;
        }
        let Some((t, channel, data)) = row(line).filter(|(t, _, _)| *t >= previous) else {
            a.damaged += 1;
            pending = None;
            continue;
        };
        previous = t;
        if channel == "ibus" {
            let before = a.packets.len();
            ibus::line(&format!("({t}) ibus {data}"), &mut a);
            if a.packets.len() == before {
                pending = None
            } else if let Some(p) = pending.as_mut() {
                p.frames += 1
            }
            continue;
        }
        let Some(bytes) = ds2::octets(data).filter(|x| ds2::valid(x)) else {
            a.damaged += 1;
            pending = None;
            continue;
        };
        let source = format!("DS2 {:02X}", bytes[0]);
        match channel {
            "pin8-tx" => {
                if pending.is_some() {
                    a.skipped += 1
                }
                let msg = format!("Recorded request · service {:02X}", bytes[2]);
                a.events.push(format!("{t:.6}  {source}  {msg}"));
                pending = Some(Pending {
                    index: a.packets.len(),
                    start: t,
                    request: bytes.clone(),
                    frames: 0,
                });
                a.packets.push(Packet {
                    source,
                    time: t,
                    bytes,
                    description: Some(msg),
                });
            }
            "pin8-rx" => {
                let Some(p) = pending.take().filter(|p| {
                    t > p.start
                        && t - p.start <= 5.
                        && p.request[0] == bytes[0]
                        && p.request != bytes
                }) else {
                    a.damaged += 1;
                    continue;
                };
                ds2::record(t, bytes, &mut a, &mut sources);
                let text = format!(
                    "Pin 8 window · {source} · {:.6}–{t:.6} s · I-bus frames in file order · {} · timing only",
                    p.start, p.frames
                );
                windows.push((a.packets.len() - 1, text));
                spans.push((p.index, a.packets.len() - 1));
            }
            _ => {
                a.damaged += 1;
                pending = None
            }
        }
    }
    if pending.is_some() {
        a.skipped += 1
    }
    // Avoid even a timing association if the recorded order is ambiguous.
    if a.damaged == 0 && !a.truncated {
        for (i, text) in windows {
            a.events.push(text.clone());
            a.packets[i].description =
                Some(format!("{text} · status {:02X}", a.packets[i].bytes[2]));
        }
    } else {
        a.events
            .push("Damaged or truncated paired trace. Withholding timing associations.".into());
    }
    a.responders = sources.into_iter().collect();
    ibus::compare(&mut a, &spans);
    a
}
