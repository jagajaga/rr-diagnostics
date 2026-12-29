//! Strict raw capture import. Never infer diagnostic services from broadcasts.
use super::{Analysis, Packet};
use std::collections::BTreeMap;

pub(crate) const HEADER: &str = "host_us,adapter_us,bus,id,flags,data";
#[derive(Debug, uniffi::Record, serde::Serialize)]
pub struct EventMarker {
    pub number: u32,
    pub time: f64,
    pub compared: u32,
    pub changed: u32,
    pub differences: Vec<String>,
}
#[derive(Default)]
struct Samples {
    count: usize,
    first: u64,
    varies: u64,
}
impl Samples {
    fn add(&mut self, bytes: &[u8]) {
        let mut buf = [0; 8];
        buf[..bytes.len()].copy_from_slice(bytes);
        let value = u64::from_be_bytes(buf);
        if self.count == 0 {
            self.first = value
        }
        self.varies |= self.first ^ value;
        self.count += 1;
    }
}
fn compare(mark: &mut EventMarker, packets: &[Packet]) {
    let start = packets.partition_point(|p| p.time < mark.time - 1.);
    let end = packets.partition_point(|p| p.time <= mark.time + 1.);
    let mut groups = BTreeMap::<&str, (usize, Samples, Samples)>::new();
    for p in &packets[start..end] {
        let (size, before, after) = groups
            .entry(&p.source)
            .or_insert_with(|| (p.bytes.len(), Samples::default(), Samples::default()));
        if *size != p.bytes.len() {
            *size = 0
        }
        if p.time < mark.time {
            before.add(&p.bytes)
        }
        if p.time > mark.time {
            after.add(&p.bytes)
        }
    }
    for (name, (size, before, after)) in groups {
        if size == 0 || before.count < 2 || after.count < 2 {
            continue;
        }
        mark.compared += 1;
        let mask = (before.first ^ after.first) & !(before.varies | after.varies);
        if mask == 0 {
            continue;
        }
        mark.changed += 1;
        if mark.differences.len() >= 20 {
            continue;
        }
        let field = |bits: u64| crate::gateway::hex(&bits.to_be_bytes()[..size]);
        mark.differences.push(format!(
            "{name} · mask {} · {} → {} · {} / {} frames",
            field(mask),
            field(before.first & mask),
            field(after.first & mask),
            before.count,
            after.count
        ));
    }
}
fn parse(line: &str, last: u64, a: &mut Analysis) -> Option<u64> {
    if line.len() > 100 || a.clip_status.is_some() {
        return None;
    }
    let mut fields = line.split(',');
    let us = fields.next()?.parse::<u64>().ok()?;
    let time = us as f64 / 1e6;
    let (ticks, bus, id, flags, data) = (
        fields.next()?,
        fields.next()?,
        fields.next()?,
        fields.next()?,
        fields.next()?,
    );
    if fields.next().is_some() || us < last || us > 200_000_000 {
        return None;
    }
    if ticks.is_empty() && flags.is_empty() && data.is_empty() {
        match bus {
            "mark" => {
                let number = id.parse::<u32>().ok()?;
                if !(1..=64).contains(&number)
                    || a.markers.last().is_some_and(|m| m.number + 1 != number)
                {
                    return None;
                }
                a.markers.push(EventMarker {
                    number,
                    time,
                    compared: 0,
                    changed: 0,
                    differences: vec![],
                });
                a.events.push(format!("{time:.6}  Marker {number}"));
            }
            "end" if matches!(id, "next" | "elapsed" | "stopped" | "partial") => {
                a.clip_status = Some(id.into());
                a.events.push(format!("{time:.6}  Clip end · {id}"));
            }
            _ => return None,
        }
        return Some(us);
    }
    let tick = ticks.parse::<u32>().ok()?;
    if !matches!(bus, "hs0" | "ms0")
        || flags.len() != 8
        || !flags.bytes().all(|c| c.is_ascii_hexdigit())
        || !id.bytes().all(|c| c.is_ascii_hexdigit())
        || data.len() > 16
    {
        return None;
    }
    let status = u32::from_str_radix(flags, 16).ok()?;
    let extended = status & 0x100 != 0;
    if status & 0xc0000001 != 0
        || id.len() != if extended { 8 } else { 3 }
        || u32::from_str_radix(id, 16).ok()? > if extended { 0x1fffffff } else { 0x7ff }
    {
        return None;
    }
    let bytes = if data.is_empty() {
        vec![]
    } else {
        super::ds2::octets(data)?
    };
    let description = format!("Adapter tick {tick} · flags {status:08X}");
    a.packets.push(Packet {
        source: format!("{bus} {}", id.to_ascii_uppercase()),
        time,
        bytes,
        description: Some(description),
    });
    Some(us)
}
pub(super) fn read(log: &str) -> Analysis {
    let mut a = Analysis::default();
    let mut last = 0;
    for (i, line) in log.lines().enumerate().skip(1) {
        if i >= 100000 {
            a.truncated = true;
            break;
        }
        if let Some(t) = parse(line, last, &mut a) {
            last = t
        } else {
            a.damaged += 1
        }
    }
    if a.clip_status.is_none() {
        a.clip_status = Some("missing footer".into());
        a.truncated = true
    }
    if a.clip_status.as_deref() == Some("partial") {
        a.truncated = true;
    }
    if a.damaged != 0 || a.truncated {
        a.events
            .push("Incomplete recording · marker comparisons withheld".into());
    } else {
        for m in &mut a.markers {
            compare(m, &a.packets)
        }
    }
    a
}

// A normal file import still has its original per-clip limit. Only the
// dedicated recording grant contains a single stream across all rotations.
pub(crate) const MAX_FRAMES: usize = 2_000_000;

#[cfg(any(feature = "mcp", test))]
pub(crate) fn recording(log: &str) -> Option<Analysis> {
    use std::collections::BTreeSet;
    if log.len() > crate::bridge::TIMELINE_LIMIT || !log.ends_with('\n') {
        return None;
    }
    let mut lines = log.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let mut a = Analysis::default();
    let mut last = 0;
    let mut sources = BTreeSet::new();
    for line in lines {
        let n = a.packets.len();
        last = parse(line, last, &mut a)?;
        if a.packets.len() != n {
            let frame = &a.packets[n];
            // Bound memory for untrusted high-cardinality data and downstream
            // source grouping, including marker, calendar and label comparisons.
            if !sources.contains(&frame.source) {
                sources.insert(frame.source.clone());
            }
            if a.packets.len() > MAX_FRAMES || sources.len() > 8192 {
                return None;
            }
        }
    }
    if a.packets.is_empty()
        || !matches!(a.clip_status.as_deref(), Some("elapsed" | "stopped"))
        || a.markers.first().is_some_and(|m| m.number != 1)
    {
        return None;
    }
    for m in &mut a.markers {
        compare(m, &a.packets);
    }
    super::time_evidence::detect(&mut a);
    super::exchanges::detect(&mut a);
    super::broadcast::detect(&mut a);
    super::heater_can::detect(log, &mut a);
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeline_grant_requires_one_complete_recording() {
        let log = include_str!("../../tests/timeline.csv");
        let a = recording(log).unwrap();
        assert_eq!((a.packets.len(), a.markers.len()), (8, 1));
        assert_eq!(a.markers[0].changed, 1);
        assert!(a.vins.is_empty() && a.faults.is_empty() && a.uds_sources.is_empty());
        for malformed in [
            log.replace("mark,1", "mark,2"),
            log.replace("stopped", "partial"),
            log.replace("stopped", "next"),
            log.replace("ms0", "ms1"),
            log.replace("00000321", "321"),
            log.replace("900000,,mark", "1,,mark"),
            log.replace("2000000,,end", "200000001,,end"),
            log.replace("2000000,,end,stopped,,", ""),
            format!("{log}{log}"),
            format!("{HEADER}\n1000000,,end,elapsed,,\n"),
        ] {
            assert!(recording(&malformed).is_none());
        }
    }

    #[test]
    fn timeline_grant_bounds_source_count() {
        use std::fmt::Write as _;
        let mut log = format!("{HEADER}\n");
        for i in 0..8192 {
            writeln!(log, "{i},0,ms0,{i:08X},00000100,FF").unwrap();
        }
        let end = "10000,,end,elapsed,,\n";
        assert!(recording(&format!("{log}{end}")).is_some());
        assert!(recording(&format!("{log}8192,0,hs0,321,00000000,FF\n{end}")).is_none());
    }
}
