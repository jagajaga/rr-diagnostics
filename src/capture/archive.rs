//! Reconstruct indexed snapshot coverage from the response stream. File
//! metadata can disqualify an incomplete read, never certify a successful one.
use super::{Analysis, Packet, dtc};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAX_RECORDS: usize = 32;
pub(crate) type Key = [u8; 4];

#[derive(uniffi::Record, Debug, serde::Serialize)]
pub struct SnapshotCoverage {
    pub source: String,
    pub listed: u32,
    pub received: u32,
    pub verified: bool,
    pub reason: String,
    pub missing: Vec<String>,
    pub unlisted: Vec<String>,
}

fn label(k: &Key) -> String {
    format!("{}-{:02X} #{:02X}", dtc(k), k[2], k[3])
}

pub(crate) fn index(bytes: &[u8]) -> Result<Vec<Key>, &'static str> {
    let rows = bytes
        .strip_prefix(&[0x59, 3])
        .ok_or("Missing snapshot index")?;
    if rows.len() % 4 != 0 {
        return Err("Malformed snapshot index");
    }
    if rows.len() / 4 > MAX_RECORDS {
        return Err("Snapshot index exceeds 32 records");
    }
    let mut keys = vec![];
    for row in rows.chunks_exact(4) {
        let key: Key = row.try_into().unwrap();
        if key[..3] == [0, 0, 0] || key[3] == 0xff || keys.contains(&key) {
            return Err("Invalid or duplicate snapshot index entry");
        }
        keys.push(key);
    }
    Ok(keys)
}

pub(crate) fn valid_faults(data: &[u8]) -> bool {
    let [0x59, 2, mask, records @ ..] = data else {
        return false;
    };
    let mut seen = BTreeSet::new();
    records.len() % 4 == 0
        && records
            .chunks_exact(4)
            .all(|row| row[..3] != [0, 0, 0] && row[3] & mask & 0xaf != 0 && seen.insert(&row[..3]))
}

pub(crate) fn record_key(bytes: &[u8]) -> Option<Key> {
    match bytes {
        [0x59, 4, a, b, c, _, n, count, rest @ ..]
            if *n != 0xff && *count > 0 && rest.len() >= 3 * usize::from(*count) =>
        {
            Some([*a, *b, *c, *n])
        }
        _ => None,
    }
}

fn sequence(packets: &[&Packet], keys: &[Key]) -> Result<usize, &'static str> {
    let mut positive = vec![];
    let mut pending = false;
    for p in packets {
        let expected = if positive.is_empty() { 0x22 } else { 0x19 };
        if p.bytes == [0x7f, expected, 0x78] {
            pending = true;
            continue;
        }
        if p.bytes.first() == Some(&0x7f) {
            return Err("A diagnostic request was refused");
        }
        pending = false;
        positive.push(p.bytes.as_slice());
    }
    if pending {
        return Err("Unanswered pending response");
    }
    let [vin, faults, first, tail @ ..] = positive.as_slice() else {
        return Err("Missing opening replies or rechecks");
    };
    if !vin.starts_with(&[0x62, 0xf1, 0x90])
        || !valid_faults(faults)
        || !first.starts_with(&[0x59, 3])
    {
        return Err("Expected VIN, fault list and snapshot index in order");
    }
    if tail.len() != keys.len() + 2 {
        return Err("Missing or extra replies in the collection");
    }
    let (records, checks) = tail.split_at(keys.len());
    if !records
        .iter()
        .zip(keys)
        .all(|(p, key)| record_key(p) == Some(*key))
    {
        return Err("Snapshot order or identity differs from the index");
    }
    if checks[0] != *first {
        return Err("Snapshot index changed or recheck missing");
    }
    if checks[1] != *faults {
        return Err("Fault list changed or recheck missing");
    }
    Ok((faults.len() - 3) / 4)
}

pub(super) fn summarize(a: &mut Analysis) {
    let tagged = a
        .scan_outcome
        .as_ref()
        .is_some_and(|s| s.operation == "archive");
    let mut groups = BTreeMap::<&str, Vec<&Packet>>::new();
    for p in &a.packets {
        if !p.source.starts_with("K-line ")
            && !p.source.starts_with("DS2 ")
            && !p.source.starts_with("I-bus ")
        {
            groups.entry(&p.source).or_default().push(p);
        }
    }
    let clean = !a.truncated
        && a.damaged == 0
        && a.skipped == 0
        && a.sequence_gaps == 0
        && !a
            .scan_outcome
            .as_ref()
            .is_some_and(|s| s.cleanup_uncertain || s.incomplete || s.unanswered_windows != 0);
    for (source, packets) in groups {
        let first = packets.iter().find(|p| p.bytes.starts_with(&[0x59, 3]));
        let records: Vec<_> = packets
            .iter()
            .filter_map(|p| record_key(&p.bytes))
            .collect();
        if first.is_none() && records.is_empty() && !tagged {
            continue;
        }
        let parsed = index(first.map_or(&[], |p| p.bytes.as_slice()));
        let keys = parsed.as_deref().unwrap_or(&[]);
        let expected = keys.iter().copied().collect::<BTreeSet<_>>();
        let got = records.iter().copied().collect::<BTreeSet<_>>();
        let listed = first.map_or(0, |p| (p.bytes.len() - 2) / 4);
        let received = expected.intersection(&got).count();
        let check = if !clean {
            Err("Incomplete or damaged recording")
        } else if !tagged && a.scan_outcome.is_some() {
            Err("Separate read with no archive rechecks")
        } else if let Err(message) = parsed {
            Err(message)
        } else if packets.len() != a.packets.len()
            || !a
                .uds_sources
                .iter()
                .any(|u| u.source == source && u.vin_reply && u.module_candidate.is_some())
        {
            Err("Need a single known route with its own VIN response")
        } else if packets.windows(2).any(|p| p[0].time > p[1].time) {
            Err("Recording times out of order")
        } else if records.len() != got.len() {
            Err("Duplicate snapshot response")
        } else if received != keys.len() {
            Err("Listed snapshots missing")
        } else if got != expected {
            Err("Unlisted snapshots received")
        } else {
            sequence(&packets, keys)
        };
        if let Ok(count) = check {
            // The identical closing fault list verifies the opening one. Keep
            // both packets and both reply counts but present each fault once.
            a.faults.truncate(count);
        }
        let reason = check
            .err()
            .unwrap_or("Fault list and index match both reads")
            .to_string();
        a.events.push(format!(
            "Snapshot coverage · {source} · {received}/{listed} · {reason}"
        ));
        a.snapshot_coverage.push(SnapshotCoverage {
            source: source.to_owned(),
            listed: listed as u32,
            received: received as u32,
            verified: check.is_ok(),
            reason,
            missing: expected.difference(&got).map(label).collect(),
            unlisted: got
                .difference(&expected)
                .take(MAX_RECORDS)
                .map(label)
                .collect(),
        });
    }
}
