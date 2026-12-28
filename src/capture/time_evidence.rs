//! Offline comparison of independent observations against already approved raw frames.
//! Equality does not distinguish a periodic report, a command, or unrelated data.
use super::Analysis;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
enum Format {
    Binary,
    Bcd,
    ReverseBinary,
    ReverseBcd,
    Text,
}
impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Binary => "binary HM",
            Self::Bcd => "BCD HM",
            Self::ReverseBinary => "binary MH",
            Self::ReverseBcd => "BCD MH",
            Self::Text => "ASCII HH:MM",
        }
    }
}
type Pattern = (usize, Format);
fn patterns(s: &str) -> Result<Vec<(Format, Vec<u8>)>, String> {
    let bad = "Use two-digit 24-hour HH:MM readings";
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' || ![0, 1, 3, 4].iter().all(|i| b[*i].is_ascii_digit()) {
        return Err(bad.into());
    }
    let h = (b[0] - 48) * 10 + b[1] - 48;
    let m = (b[3] - 48) * 10 + b[4] - 48;
    if h > 23 || m > 59 {
        return Err(bad.into());
    }
    let pack = |v: u8| (v / 10) << 4 | (v % 10);
    Ok(vec![
        (Format::Binary, vec![h, m]),
        (Format::Bcd, vec![pack(h), pack(m)]),
        (Format::ReverseBinary, vec![m, h]),
        (Format::ReverseBcd, vec![pack(m), pack(h)]),
        (Format::Text, b.to_vec()),
    ])
}
#[derive(Default)]
struct Group {
    counts: Vec<usize>,
    matches: BTreeSet<Pattern>,
}
pub fn match_clock(
    a: &Analysis,
    observations: &[(f64, String)],
    radius_ms: u16,
) -> Result<Value, String> {
    if a.truncated
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.skipped != 0
        || a.packets.is_empty()
        || a.packets.iter().any(|p| {
            p.source.starts_with("K-line ")
                || p.source.starts_with("csv")
                || p.bytes.len() > 8
                || !p.source.contains(' ')
        })
        || a.packets.windows(2).any(|p| p[0].time > p[1].time)
    {
        return Err("Require a clean single raw CAN clip or time-ordered candump recording".into());
    }
    if !(3..=32).contains(&observations.len()) || !(1..=2000).contains(&radius_ms) {
        return Err("Use 3 to 32 observations and a radius from 1 to 2000 milliseconds".into());
    }
    let radius = f64::from(radius_ms) / 1000.;
    let mut groups = BTreeMap::<(&str, usize), Group>::new();
    let mut hours = BTreeSet::new();
    let mut minutes = BTreeSet::new();
    for (i, (time, s)) in observations.iter().enumerate() {
        let patterns = patterns(s)?;
        hours.insert(&s[..2]);
        minutes.insert(&s[3..]);
        if !time.is_finite()
            || *time < 0.
            || (i > 0 && *time - radius <= observations[i - 1].0 + radius)
        {
            return Err("Use ordered observations with disjoint windows".into());
        }
        let start = a.packets.partition_point(|p| p.time < *time - radius);
        let end = a.packets.partition_point(|p| p.time <= *time + radius);
        if start == end {
            return Err(format!("No packets around observation {}", i + 1));
        }
        for p in &a.packets[start..end] {
            let key = (p.source.as_str(), p.bytes.len());
            if i == 0 && !groups.contains_key(&key) {
                let mut g = Group {
                    counts: vec![0; observations.len()],
                    ..Default::default()
                };
                for (f, pattern) in &patterns {
                    for (offset, bytes) in p.bytes.windows(pattern.len()).enumerate() {
                        if bytes == pattern {
                            g.matches.insert((offset, *f));
                        }
                    }
                }
                groups.insert(key, g);
            }
            if let Some(g) = groups.get_mut(&key) {
                g.counts[i] += 1;
                g.matches.retain(|(j, f)| {
                    patterns
                        .iter()
                        .any(|(format, bytes)| f == format && p.bytes[*j..].starts_with(bytes))
                });
            }
        }
        groups.retain(|_, g| g.counts[i] != 0);
    }
    if minutes.len() < 3 {
        return Err("Use at least three distinct observed minute values".into());
    }
    let mut found = Vec::new();
    let mut total = 0;
    for ((source, length), g) in &groups {
        for (byte_index, f) in &g.matches {
            total += 1;
            if found.len() < 50 {
                found.push(json!({"source":source,"length":length,"byte_index":byte_index,"format":f.name(),"frames_per_window":g.counts}));
            }
        }
    }
    Ok(
        json!({"groups_compared":groups.len(),"distinct_hours":hours.len(),"distinct_minutes":minutes.len(),
        "total":total,"candidates":found,"limit":50,"warning":"Matching bytes only. A constant hour is untested. Verify on independent repeated observations. No evidence of origin, direction, time setting or replay safety. Absence of matches cannot exclude other formats or routes."}),
    )
}

#[derive(uniffi::Record, Debug, serde::Serialize)]
pub struct CalendarCandidate {
    pub source: String,
    pub first: String,
    pub last: String,
    pub frames: u32,
    pub advances: u32,
    pub minute_rollovers: u32,
    pub worst_drift_seconds: f64,
}
// Binary YY MM DD hh mm ss is a hypothesis from two independent captures
// on one later car. Check calendar validity and track elapsed time, not an ID.
fn calendar(bytes: &[u8]) -> Option<(i64, String)> {
    let [_, _, y, m, d, h, mi, s] = *bytes else {
        return None;
    };
    if y > 99 || !(1..=12).contains(&m) || d == 0 || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    let month_days = [
        31,
        if y % 4 == 0 { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d > month_days[usize::from(m - 1)] {
        return None;
    }
    let year = i64::from(y);
    let days = 365 * year
        + (year + 3) / 4
        + month_days[..usize::from(m - 1)]
            .iter()
            .map(|&v| i64::from(v))
            .sum::<i64>()
        + i64::from(d - 1);
    let seconds = days * 86400 + i64::from(h) * 3600 + i64::from(mi) * 60 + i64::from(s);
    Some((
        seconds,
        format!("20{y:02}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}"),
    ))
}
pub(super) fn detect(a: &mut Analysis) {
    if a.truncated || a.damaged != 0 || a.skipped != 0 {
        return;
    }
    let mut groups = BTreeMap::<&str, Vec<&super::Packet>>::new();
    for p in &a.packets {
        if !p.source.starts_with("K-line ") {
            groups.entry(&p.source).or_default().push(p);
        }
    }
    for (name, frames) in groups {
        if frames.len() < 11 {
            continue;
        }
        let Some((base, first)) = calendar(&frames[0].bytes) else {
            continue;
        };
        let start = frames[0].time;
        let mut last_time = start;
        let mut last = base;
        let mut count = 0;
        let mut changes = 0;
        let mut drift = 0.0f64;
        if !frames.iter().all(|p| {
            let Some((now, _)) = calendar(&p.bytes) else {
                return false;
            };
            if now < last || p.time < last_time {
                return false;
            }
            drift = drift.max(((now - base) as f64 - (p.time - start)).abs());
            if drift > 1.5 {
                return false;
            }
            if now > last {
                count += 1;
            }
            if last % 60 == 59 && now == last + 1 {
                changes += 1;
            }
            last = now;
            last_time = p.time;
            true
        }) || count < 10
            || last_time - start < 10.
        {
            continue;
        }
        let (_, end) = calendar(&frames.last().unwrap().bytes).unwrap();
        a.events.push(format!(
            "Calendar candidate · {name} · {first} → {end} · time source and setting path unknown"
        ));
        a.calendar_candidates.push(CalendarCandidate {
            source: name.into(),
            first,
            last: end,
            frames: frames.len() as u32,
            advances: count,
            minute_rollovers: changes,
            worst_drift_seconds: drift,
        });
        if a.calendar_candidates.len() == 20 {
            break;
        }
    }
}
