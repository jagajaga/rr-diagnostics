//! Passive fragment counts only. See docs/configuration.md for observed vehicles.
use super::{Analysis, Packet, inspect_log};
use std::collections::BTreeMap;

#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct ConfigurationBroadcast {
    pub source: String,
    pub kind: String,
    pub year: u16,
    pub engine: String,
    pub frames: u32,
    pub slots: u32,
    pub repeated: u32,
    pub singles: Vec<u32>,
    pub missing: Vec<u32>,
    pub conflicts: Vec<u32>,
    pub complete_cycles: u32,
    pub minimum_repeats: u32,
}

#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct BlockDifference {
    pub source: String,
    pub kind: String,
    pub compared_bytes: u32,
    pub changed_offsets: Vec<u32>,
    pub excluded_slots: Vec<u32>,
}

#[derive(uniffi::Record, serde::Serialize, Debug, Default)]
pub struct BroadcastComparison {
    pub error: String,
    pub first_gaps: u32,
    pub second_gaps: u32,
    pub blocks: Vec<BlockDifference>,
}

#[derive(Default, Clone)]
struct Slot {
    first: [u8; 7],
    count: u32,
    conflict: bool,
}
impl Slot {
    fn stable(&self) -> bool {
        self.count >= 2 && !self.conflict
    }
}

struct Block {
    slots: Vec<Slot>,
    frames: u32,
    start: f64,
    last: f64,
    run: usize,
    cycles: u32,
    invalid: bool,
}
impl Block {
    fn new(n: usize, start: f64) -> Self {
        Self {
            slots: vec![Slot::default(); n],
            frames: 0,
            start,
            last: start,
            run: 0,
            cycles: 0,
            invalid: false,
        }
    }

    fn observe(&mut self, p: &Packet) {
        let [index, bytes @ ..] = p.bytes.as_slice() else {
            self.invalid = true;
            return;
        };
        let i = usize::from(*index);
        if bytes.len() != 7
            || i == 0
            || i > self.slots.len()
            || (self.frames > 0 && p.time <= self.last)
        {
            self.invalid = true;
            return;
        }
        let slot = &mut self.slots[i - 1];
        if slot.count == 0 {
            slot.first.copy_from_slice(bytes);
        } else if slot.first != bytes {
            // Even a single dissent disqualifies all seven bytes.
            slot.conflict = true;
        }
        slot.count += 1;
        self.frames += 1;
        self.last = p.time;
        self.run = if i == 1 || i == self.run + 1 { i } else { 0 };
        if self.run == self.slots.len() {
            self.cycles += 1;
            self.run = 0;
        }
    }

    fn identity(&self) -> Option<(String, crate::Profile)> {
        if self.invalid
            || !self.slots[..3].iter().all(Slot::stable)
            || !self.slots[3..].iter().any(Slot::stable)
        {
            return None;
        }
        let bytes: Vec<_> = self.slots[..3]
            .iter()
            .flat_map(|s| s.first)
            .skip(3)
            .take(17)
            .collect();
        if !bytes
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return None;
        }
        let vin = String::from_utf8(bytes).ok()?;
        let profile = crate::identify(vin.clone())?;
        Some((vin, profile))
    }

    fn describe(&self, source: &str, profile: &crate::Profile) -> ConfigurationBroadcast {
        let mut result = ConfigurationBroadcast {
            source: source.into(),
            kind: if self.slots.len() == 28 {
                "VIN block"
            } else {
                "Companion"
            }
            .into(),
            year: profile.year,
            engine: profile.engine.clone(),
            frames: self.frames,
            slots: self.slots.len() as u32,
            repeated: 0,
            singles: vec![],
            missing: vec![],
            conflicts: vec![],
            complete_cycles: self.cycles,
            minimum_repeats: self.slots.iter().map(|s| s.count).min().unwrap_or(0),
        };
        for (i, s) in self.slots.iter().enumerate() {
            let number = i as u32 + 1;
            match s.count {
                0 => result.missing.push(number),
                1 => result.singles.push(number),
                _ if s.conflict => result.conflicts.push(number),
                _ => result.repeated += 1,
            }
        }
        result
    }
}

// Keep the full source key, including logger epoch and ID padding. An unknown
// logger width is never silently joined to a known standard or extended ID.
fn collect(a: &Analysis) -> BTreeMap<&str, Block> {
    let mut blocks = BTreeMap::new();
    if a.truncated || a.damaged != 0 {
        return blocks;
    }
    for p in &a.packets {
        let Some((_, id)) = p.source.split_once(' ') else {
            continue;
        };
        let n = match id {
            "17D1FFF0" if p.source == "hs0 17D1FFF0" => 28,
            "13DC2080" if p.source == "ms0 13DC2080" => 28,
            "401" | "00000401" => 28,
            "400" | "00000400" => 36,
            _ => continue,
        };
        if blocks.len() >= 32 && !blocks.contains_key(p.source.as_str()) {
            return BTreeMap::new();
        }
        blocks
            .entry(p.source.as_str())
            .or_insert_with(|| Block::new(n, p.time))
            .observe(p);
    }
    blocks
}

/// Only used with the current connection's own raw recording. No VIN is
/// accepted from the UI, a saved capture or an MCP request.
pub(crate) fn diesel_identity(a: &Analysis) -> Option<String> {
    if a.skipped != 0 || a.sequence_gaps != 0 {
        return None;
    }
    let blocks = collect(a);
    let (vin, profile) = blocks.get("hs0 17D1FFF0")?.identity()?;
    (blocks.len() == 1 && profile.year == 2008 && profile.engine == "3.6 TDV8").then_some(vin)
}

pub(super) fn detect(a: &mut Analysis) {
    let blocks = collect(a);
    let mut results = Vec::new();
    for (&source, block) in &blocks {
        if block.slots.len() != 28 {
            continue;
        }
        let Some((_, profile)) = block.identity() else {
            continue;
        };
        // The 2008 diesel broadcasts the same VIN on two buses. Each
        // source must independently meet the existing repetition rules.
        // Never reconstruct one identity across buses or authorize a scan.
        if matches!(source, "hs0 17D1FFF0" | "ms0 13DC2080")
            && (profile.year != 2008 || profile.engine != "3.6 TDV8")
        {
            continue;
        }
        results.push(block.describe(source, &profile));
        // Only the 2010 recordings support looking for this companion.
        let other = format!("{}0", &source[..source.len() - 1]);
        if profile.year == 2010
            && let Some(c) = blocks.get(other.as_str())
            && !c.invalid
            && c.start < block.last
            && block.start < c.last
            && c.slots.iter().all(|s| s.count > 0)
            && c.slots.iter().any(Slot::stable)
        {
            results.push(c.describe(&other, &profile));
        }
    }
    a.configuration_broadcasts = results;
}

#[uniffi::export]
pub fn compare_broadcasts(first: String, second: String) -> BroadcastComparison {
    let mut result = BroadcastComparison::default();
    if first.len().max(second.len()) > 8 * 1024 * 1024 {
        result.error = "Each raw recording must be 8 MiB or smaller.".into();
        return result;
    }
    let logger = |s: &str| s.lines().next() == Some("epoch,seq,ms,id,dlc,data");
    if logger(&first) != logger(&second) {
        result.error = "Logger CSV has unknown identifier width. Compare like formats.".into();
        return result;
    }
    let a = inspect_log(first, true);
    let b = inspect_log(second, true);
    result.first_gaps = a.sequence_gaps;
    result.second_gaps = b.sequence_gaps;
    let left = collect(&a);
    let right = collect(&b);
    // Reject multiple or incomplete candidate identities, even on different buses.
    let one = |blocks: &BTreeMap<&str, Block>| {
        blocks.values().filter(|v| v.slots.len() == 28).count() == 1
    };
    let Some(primary) = a.configuration_broadcasts.first().filter(|p| {
        one(&left)
            && one(&right)
            && b.configuration_broadcasts
                .first()
                .is_some_and(|q| q.source == p.source)
    }) else {
        result.error = "Need one matching VIN block source in each undamaged raw recording. Check bus, ID width and logger epoch.".into();
        return result;
    };
    let source = primary.source.as_str();
    if left[source].identity().map(|x| x.0) != right[source].identity().map(|x| x.0) {
        result.error = "The observed vehicle identifiers differ.".into();
        return result;
    }
    for p in &a.configuration_broadcasts {
        if !b
            .configuration_broadcasts
            .iter()
            .any(|q| q.source == p.source)
        {
            continue;
        }
        let source = p.source.as_str();
        let mut diff = BlockDifference {
            source: p.source.clone(),
            kind: p.kind.clone(),
            compared_bytes: 0,
            changed_offsets: vec![],
            excluded_slots: vec![],
        };
        for (i, (x, y)) in left[source]
            .slots
            .iter()
            .zip(&right[source].slots)
            .enumerate()
        {
            if !x.stable() || !y.stable() {
                diff.excluded_slots.push(i as u32 + 1);
                continue;
            }
            diff.compared_bytes += 7;
            for (j, (u, v)) in x.first.iter().zip(&y.first).enumerate() {
                if u != v {
                    diff.changed_offsets.push((i * 7 + j) as u32);
                }
            }
        }
        result.blocks.push(diff);
    }
    result
}
