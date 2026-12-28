//! Test independently observed text against a recording. Never transmit or infer a service.
use super::{Analysis, Packet, Pending};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Windows<'a> = Vec<Vec<&'a Packet>>;

// A second hypothesis for classic CAN. Require complete normal-addressed PDUs
// inside the same window and source. No flow control, address or sender inference.
pub(super) fn assemble(packets: &[&Packet]) -> Option<Vec<(f64, Vec<u8>)>> {
    let mut messages = vec![];
    let mut pending: Option<Pending> = None;
    for packet in packets {
        let bytes = &packet.bytes;
        match (pending.take(), *bytes.first()?) {
            (None, n @ 1..=7) => {
                messages.push((packet.time, bytes.get(1..=usize::from(n))?.to_vec()))
            }
            (None, 0x10) if bytes.len() == 8 && (8..=64).contains(&bytes[1]) => {
                pending = Some(Pending {
                    time: packet.time,
                    total: usize::from(bytes[1]),
                    seq: 1,
                    buf: bytes[2..].to_vec(),
                });
            }
            (Some(mut p), pci) if pci == (0x20 | p.seq) && packet.time - p.time <= 1. => {
                let need = (p.total - p.buf.len()).min(7);
                p.buf.extend_from_slice(bytes.get(1..=need)?);
                if p.buf.len() == p.total {
                    messages.push((packet.time, p.buf));
                } else {
                    p.time = packet.time;
                    p.seq += 1;
                    pending = Some(p);
                }
            }
            _ => return None,
        }
    }
    pending.is_none().then_some(messages)
}

// At a given offset require all samples to agree, including the return trial.
// A control must contain enough bytes to rule out even the longest label.
fn offsets(
    data: &[Vec<Vec<u8>>],
    observations: &[(f64, String)],
    labels: &BTreeSet<&str>,
) -> Vec<usize> {
    let index = observations
        .iter()
        .position(|(_, s)| !s.is_empty())
        .unwrap();
    let longest = labels.iter().map(|s| s.len()).max().unwrap();
    let mut hits = vec![];
    for offset in 0..data[index][0].len() {
        if data.iter().zip(observations).all(|(messages, (_, label))| {
            messages.iter().all(|bytes| {
                let Some(tail) = bytes.get(offset..) else {
                    return false;
                };
                if label.is_empty() {
                    tail.len() >= longest && !labels.iter().any(|s| tail.starts_with(s.as_bytes()))
                } else {
                    tail.starts_with(label.as_bytes())
                }
            })
        }) {
            hits.push(offset);
        }
    }
    hits
}

pub fn match_display(
    a: &Analysis,
    observations: &[(f64, String)],
    radius_ms: u16,
) -> Result<Value, String> {
    if a.truncated
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.skipped != 0
        || a.packets.is_empty()
        || a.packets.len()
            > if a.clip_status.is_some() {
                super::timeline::MAX_FRAMES
            } else {
                100_000
            }
        || a.packets.iter().any(|p| {
            !(0.0..1e11).contains(&p.time)
                || p.source.starts_with("csv")
                || p.source.starts_with("K-line ")
                || !p.source.contains(' ')
                || p.bytes.len() > 8
                || (p.description.is_some() && a.clip_status.is_none())
        })
        || a.packets.windows(2).any(|p| p[0].time > p[1].time)
    {
        return Err("Require a clean, ordered raw CAN clip or candump log".into());
    }
    if !(5..=16).contains(&observations.len()) || !(1..=2000).contains(&radius_ms) {
        return Err("Use 5 to 16 observations with radius_ms from 1 to 2000".into());
    }
    let radius = f64::from(radius_ms) / 1000.;
    let mut labels = BTreeSet::new();
    let mut previous = None;
    let mut returned = false;
    let mut control = false;
    let mut groups = BTreeMap::<&str, Windows>::new();
    for (i, (time, text)) in observations.iter().enumerate() {
        if !(0.0..1e11).contains(time)
            || (i > 0 && *time - radius <= observations[i - 1].0 + radius)
        {
            return Err("Use ordered recording times with disjoint windows".into());
        }
        let label = text.as_str();
        if label.is_empty() {
            control = true;
        } else {
            if !(3..=32).contains(&label.len())
                || label.trim() != label
                || !label.bytes().all(|b| (32..=126).contains(&b))
            {
                return Err("Use 3 to 32 printable ASCII characters without outer spaces, or an empty control".into());
            }
            returned |= !labels.insert(label) && previous != Some(label);
            previous = Some(label);
        }
        let start = a.packets.partition_point(|p| p.time < *time - radius);
        let end = a.packets.partition_point(|p| p.time <= *time + radius);
        if start == end {
            return Err(format!("No packets around observation {}", i + 1));
        }
        for packet in &a.packets[start..end] {
            if i == 0 {
                groups
                    .entry(&packet.source)
                    .or_insert_with(|| vec![vec![]; observations.len()]);
            }
            if let Some(windows) = groups.get_mut(packet.source.as_str()) {
                windows[i].push(packet);
            }
        }
        groups.retain(|_, windows| !windows[i].is_empty());
    }
    if labels.len() < 3
        || !control
        || !returned
        || labels
            .iter()
            .zip(labels.iter().skip(1))
            .any(|(a, b)| b.starts_with(*a))
    {
        return Err("Use three distinct labels without shared prefixes of a full label, return to a previous label after a different one and include an empty control".into());
    }
    let mut candidates = vec![];
    let mut total = 0;
    for (source, windows) in &groups {
        for format in ["raw CAN", "ISO-TP hypothesis"] {
            let Some(data): Option<Vec<_>> = windows
                .iter()
                .map(|window| {
                    if format == "raw CAN" {
                        Some(window.iter().map(|p| p.bytes.clone()).collect::<Vec<_>>())
                    } else {
                        assemble(window).map(|items| items.into_iter().map(|(_, b)| b).collect())
                    }
                })
                .collect()
            else {
                continue;
            };
            for byte_index in offsets(&data, observations, &labels) {
                total += 1;
                if candidates.len() < 50 {
                    candidates.push(
                        json!({"source":source,"format":format,"byte_index":byte_index,
                        "messages_per_window":data.iter().map(Vec::len).collect::<Vec<_>>() }),
                    );
                }
            }
        }
    }
    Ok(
        json!({"sources_compared":groups.len(),"distinct_labels":labels.len(),"total":total,
        "candidates":candidates,"limit":50,
        "warning":"Literal text matches only. Formats may overlap. No evidence of sender, direction, display control or a safe command. Never replay. Other encodings and routes remain possible."}),
    )
}
