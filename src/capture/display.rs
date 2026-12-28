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
    let (labels, groups) =
        display_windows(&a.packets, observations, radius_ms, |p| p.source.as_str())?;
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

// Both transports require the same independent labels, return trial, negative
// control and non-overlapping windows. Only the grouping key differs.
fn display_windows<'a, 'b, P: std::borrow::Borrow<Packet>, K: Copy + Ord>(
    packets: &'a [P],
    observations: &'b [(f64, String)],
    radius_ms: u16,
    key: impl Fn(&'a Packet) -> K,
) -> Result<(BTreeSet<&'b str>, BTreeMap<K, Windows<'a>>), String> {
    if !(5..=16).contains(&observations.len()) || !(1..=2000).contains(&radius_ms) {
        return Err("Use 5 to 16 observations with radius_ms from 1 to 2000".into());
    }
    let radius = f64::from(radius_ms) / 1000.;
    let mut labels = BTreeSet::new();
    let mut previous = None;
    let mut returned = false;
    let mut control = false;
    let mut groups = BTreeMap::<K, Windows>::new();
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
        let start = packets.partition_point(|p| p.borrow().time < *time - radius);
        let end = packets.partition_point(|p| p.borrow().time <= *time + radius);
        if start == end {
            return Err(format!("No packets around observation {}", i + 1));
        }
        for entry in &packets[start..end] {
            let packet: &'a Packet = entry.borrow();
            let id = key(packet);
            if i == 0 {
                groups
                    .entry(id)
                    .or_insert_with(|| vec![vec![]; observations.len()]);
            }
            if let Some(windows) = groups.get_mut(&id) {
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
    Ok((labels, groups))
}

// The paired CSV parser marks both ends of a completed pin 8 exchange.
// Ordinary mixed logs have no such markers. Never match against DS2 bytes.
pub(super) fn ibus_packets(a: &Analysis) -> Result<Vec<&Packet>, String> {
    const INVALID: &str = "Require a clean, ordered, timed I-bus recording or paired pin 8 CSV";
    if a.truncated
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.skipped != 0
        || a.clip_status.is_some()
        || a.scan_outcome.is_some()
        || !(1..=100_000).contains(&a.packets.len())
    {
        return Err(INVALID.into());
    }
    let mut packets = vec![];
    let mut groups = BTreeSet::new();
    let mut pending: Option<&Packet> = None;
    let mut previous = 0.;
    let mut bytes = 0;
    for p in &a.packets {
        if !(0.0..1e11).contains(&p.time) || p.time < previous {
            return Err(INVALID.into());
        }
        previous = p.time;
        let b = p.bytes.as_slice();
        bytes += b.len();
        if bytes > 4 * 1024 * 1024 || p.time - a.packets[0].time > 3600. {
            return Err("Select at most one hour and 4 MiB of recorded frames".into());
        }
        if p.source.starts_with("DS2 ") {
            if !super::ds2::valid(b) || p.source != format!("DS2 {:02X}", b[0]) {
                return Err(INVALID.into());
            }
            let description = p.description.as_deref().ok_or(INVALID)?;
            if description.starts_with("Recorded request · service ") && pending.is_none() {
                pending = Some(p);
            } else if description.starts_with("Pin 8 window · ") && b[2] == 0xa0 {
                let request = pending.take().ok_or(INVALID)?;
                if request.source != p.source
                    || request.bytes == p.bytes
                    || request.time >= p.time
                    || p.time - request.time > 5.
                {
                    return Err(INVALID.into());
                }
            } else {
                return Err(INVALID.into());
            }
            continue;
        }
        if b.len() < 5
            || b.len() != usize::from(b[1]) + 2
            || b.iter().fold(0u8, |xor, byte| xor ^ byte) != 0
            || p.source != format!("I-bus {:02X} → {:02X}", b[0], b[2])
        {
            return Err(INVALID.into());
        }
        groups.insert((b[0], b[2], b[3]));
        if groups.len() > 4096 {
            return Err("Too many I-bus endpoint and command combinations".into());
        }
        packets.push(p);
    }
    if pending.is_some() || packets.is_empty() {
        return Err(INVALID.into());
    }
    Ok(packets)
}

pub fn match_ibus_display(
    a: &Analysis,
    observations: &[(f64, String)],
    radius_ms: u16,
) -> Result<Value, String> {
    let packets = ibus_packets(a)?;
    let (labels, groups) = display_windows(&packets, observations, radius_ms, |p| {
        (p.source.as_str(), p.bytes[3])
    })?;
    let mut candidates = vec![];
    let mut total = 0;
    for ((source, command), windows) in &groups {
        let data: Vec<Vec<Vec<u8>>> = windows
            .iter()
            .map(|window| {
                window
                    .iter()
                    .map(|p| p.bytes[4..p.bytes.len() - 1].to_vec())
                    .collect()
            })
            .collect();
        for byte_index in offsets(&data, observations, &labels) {
            total += 1;
            if candidates.len() < 50 {
                candidates.push(json!({
                    "source":source, "command":format!("{command:02X}"), "format":"I-bus data",
                    "byte_index":byte_index, "frame_byte_index":byte_index+4,
                    "messages_per_window":data.iter().map(Vec::len).collect::<Vec<_>>()
                }));
            }
        }
    }
    Ok(json!({
        "sources_compared":groups.len(), "distinct_labels":labels.len(), "total":total,
        "ignored_pin8_packets":a.packets.len()-packets.len(), "candidates":candidates,"limit":50,
        "warning":"Literal text only. Each source and destination pair is grouped by command. Byte index starts after the command. No proof of module identity, gateway forwarding or display control. Never replay."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze;

    // Synthetic labels and framing for the parser only.
    fn observations() -> Vec<(f64, String)> {
        ["", "ONE", "TWO", "SIX", "ONE"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| ((i + 1) as f64, label.to_owned()))
            .collect()
    }
    fn frame(command: u8, data: &[u8]) -> String {
        let mut b = vec![0x80, (data.len() + 3) as u8, 0xe7, command];
        b.extend(data);
        b.push(b.iter().fold(0u8, |xor, byte| xor ^ byte));
        b.iter().map(|b| format!("{b:02X}")).collect()
    }
    fn fixture() -> String {
        observations()
            .into_iter()
            .map(|(t, label)| {
                let text = if label.is_empty() { "OFF" } else { &label };
                format!(
                    "({t}) ibus {}\n",
                    frame(0x24, format!("!{text}").as_bytes())
                )
            })
            .collect()
    }
    fn check(a: &Analysis) -> Result<Value, String> {
        match_ibus_display(a, &observations(), 100)
    }

    #[test]
    fn ibus_payload_offset_and_paired_pin8_exclusion() {
        let log = fixture();
        let report = check(&analyze(log.clone())).unwrap();
        assert_eq!(report["total"], 1);
        assert_eq!(report["sources_compared"], 1);
        assert_eq!(report["ignored_pin8_packets"], 0);
        let hit = &report["candidates"][0];
        assert_eq!(
            hit,
            &json!({
                "source":"I-bus 80 → E7", "command":"24", "format":"I-bus data",
                "byte_index":1,"frame_byte_index":5,"messages_per_window":[1,1,1,1,1]
            })
        );
        let rows = log.replace(") ibus ", ",ibus,").replace('(', "");
        let csv =
            format!("seconds,channel,frame\n0.99,pin8-tx,43040047\n{rows}5.01,pin8-rx,4304A0E7\n");
        let paired = check(&analyze(csv.clone())).unwrap();
        assert_eq!(paired["ignored_pin8_packets"], 2);
        assert_eq!(paired["candidates"], report["candidates"]);
        assert!(check(&analyze(csv.replace("5.01,pin8-rx,4304A0E7\n", ""))).is_err());
        let control = format!("1,ibus,{}\n", frame(0x24, b"!OFF"));
        assert!(check(&analyze(csv.replace(&control, ""))).is_err());
    }

    #[test]
    fn ibus_mixed_untimed_malformed_or_out_of_order_rejected() {
        let log = fixture();
        for bad in [
            log.replace("(2)", "(?)"),
            log.replace("(3)", "(1)"),
            log.replace("(5)", "(3602)"),
            format!("{log}(6) ds2 4304A0E7\n"),
            format!("{log}(6) hs0 701#035902FF\n"),
            format!("{log}(6) ibus 800CE724010031373A343920207E\n"),
        ] {
            assert!(check(&analyze(bad)).is_err());
        }
        // Validate the frame again even if a caller modified a parsed log.
        for index in [0, 1, 2, 4] {
            let mut a = analyze(log.clone());
            let bytes = &mut a.packets[0].bytes;
            bytes[index] ^= 1;
            if index != 4 {
                *bytes.last_mut().unwrap() ^= 1;
            }
            assert!(check(&a).is_err());
        }
        let mut a = analyze(log);
        a.truncated = true;
        assert!(check(&a).is_err());
    }

    #[test]
    fn ibus_needs_a_negative_control_and_consistent_command() {
        let log = fixture();
        let replace =
            |old: &[u8], command, new: &[u8]| log.replace(&frame(0x24, old), &frame(command, new));
        for bad in [
            replace(b"!OFF", 0x24, b"!SIX"),
            replace(b"!OFF", 0x24, b"!"),
            replace(b"!TWO", 0x25, b"!TWO"),
            replace(b"!TWO", 0x24, b"TWO!"),
            log.replace(
                "(4) ibus",
                &format!("(3.05) ibus {}\n(4) ibus", frame(0x24, b"!ONE")),
            ),
        ] {
            assert_eq!(check(&analyze(bad)).unwrap()["total"], 0);
        }
        let a = analyze(log);
        assert!(match_ibus_display(&a, &observations(), 500).is_err());
        for (i, text) in [(0, "OFF"), (4, "NEW"), (3, "ONE PLUS")] {
            let mut obs = observations();
            obs[i].1 = text.into();
            assert!(match_ibus_display(&a, &obs, 100).is_err());
        }
    }

    #[test]
    fn ibus_excludes_command_and_checksum_and_bounds_results() {
        // Put the first letter of each four-byte label in the command.
        let mut a = String::new();
        let mut b = String::new();
        let mut suffix = String::new();
        let mut obs = observations();
        for (time, label) in &mut obs {
            if !label.is_empty() {
                label.insert(0, '!');
            }
            let text = if label.is_empty() {
                "!OFF"
            } else {
                label.as_str()
            };
            a.push_str(&format!(
                "({time}) ibus {}\n",
                frame(b'!', &text.as_bytes()[1..])
            ));
            b.push_str(&format!(
                "({time}) ibus {}\n",
                frame(b'!', text.repeat(60).as_bytes())
            ));
            // A full label appears at offset 1 only if the checksum is included.
            let prefix = text
                .bytes()
                .fold(0x80 ^ 7 ^ 0xe7 ^ b'!', |x, byte| x ^ byte);
            let mut short = vec![prefix];
            short.extend_from_slice(&text.as_bytes()[..3]);
            suffix.push_str(&format!("({time}) ibus {}\n", frame(b'!', &short)));
        }
        let compare = |log| match_ibus_display(&analyze(log), &obs, 100).unwrap();
        assert_eq!(compare(a)["total"], 0);
        assert_eq!(compare(suffix)["total"], 0);
        let result = compare(b);
        assert_eq!(result["total"], 60);
        assert_eq!(result["candidates"].as_array().unwrap().len(), 50);
    }
}
