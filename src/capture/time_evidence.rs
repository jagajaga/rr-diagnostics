//! Offline comparison of independent observations against already approved raw frames.
//! Equality does not distinguish a periodic report, a command, or unrelated data.
use super::Analysis;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
pub(super) enum Format {
    Binary,
    Bcd,
    ReverseBinary,
    ReverseBcd,
    Text,
    Meridiem,
}
impl Format {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Binary => "binary HM",
            Self::Bcd => "BCD HM",
            Self::ReverseBinary => "binary MH",
            Self::ReverseBcd => "BCD MH",
            Self::Text => "ASCII HH:MM",
            Self::Meridiem => "ASCII 12-hour time with AM/PM",
        }
    }
}
type Pattern = (usize, Format);
pub(super) fn patterns(s: &str) -> Result<Vec<(Format, Vec<u8>)>, String> {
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
        return Err("Require a clean raw CAN recording or time-ordered candump log".into());
    }
    compare_times(&a.packets, observations, radius_ms, false)
}

pub fn match_ibus_clock(
    a: &Analysis,
    observations: &[(f64, String)],
    radius_ms: u16,
) -> Result<Value, String> {
    let packets = super::display::ibus_packets(a)?;
    let mut result = compare_times(&packets, observations, radius_ms, true)?;
    result["ignored_pin8_packets"] = json!(a.packets.len() - packets.len());
    result["transport"] = json!("I-bus data after command");
    Ok(result)
}

fn compare_times<T: std::borrow::Borrow<super::Packet>>(
    packets: &[T],
    observations: &[(f64, String)],
    radius_ms: u16,
    ibus: bool,
) -> Result<Value, String> {
    if !(3..=32).contains(&observations.len()) || !(1..=2000).contains(&radius_ms) {
        return Err("Use 3 to 32 observations and a radius from 1 to 2000 milliseconds".into());
    }
    let radius = f64::from(radius_ms) / 1000.;
    let mut groups = BTreeMap::<(&str, Option<u8>, usize), Group>::new();
    let mut hours = BTreeSet::new();
    let mut minutes = BTreeSet::new();
    for (i, (time, s)) in observations.iter().enumerate() {
        let mut patterns = patterns(s)?;
        if ibus {
            // A 12-hour field with its AM/PM marker intact can be compared
            // without treating the bare numeric hour as a 24-hour time.
            let h = s[..2].parse::<u8>().unwrap();
            let hour = (h + 11) % 12 + 1;
            let suffix = if h < 12 { "AM" } else { "PM" };
            let mm = &s[3..];
            patterns.push((
                Format::Meridiem,
                format!("{hour:2}:{mm}{suffix}").into_bytes(),
            ));
            if hour < 10 {
                patterns.push((
                    Format::Meridiem,
                    format!("{hour:02}:{mm}{suffix}").into_bytes(),
                ));
            }
        }
        hours.insert(&s[..2]);
        minutes.insert(&s[3..]);
        if !time.is_finite()
            || *time < 0.
            || (i > 0 && *time - radius <= observations[i - 1].0 + radius)
        {
            return Err("Use ordered observations with disjoint windows".into());
        }
        let start = packets.partition_point(|p| p.borrow().time < *time - radius);
        let end = packets.partition_point(|p| p.borrow().time <= *time + radius);
        if start == end {
            return Err(format!("No packets around observation {}", i + 1));
        }
        for row in &packets[start..end] {
            let p = row.borrow();
            // The serial guard verified both framing and XOR. Exclude all
            // header and checksum bytes even if they happen to match a time.
            let (command, data) = if ibus {
                (Some(p.bytes[3]), &p.bytes[4..p.bytes.len() - 1])
            } else {
                (None, p.bytes.as_slice())
            };
            let key = (p.source.as_str(), command, data.len());
            if i == 0 && !groups.contains_key(&key) {
                let mut g = Group {
                    counts: vec![0; observations.len()],
                    ..Default::default()
                };
                for (f, pattern) in &patterns {
                    for (offset, bytes) in data.windows(pattern.len()).enumerate() {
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
                        .any(|(format, bytes)| f == format && data[*j..].starts_with(bytes))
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
    for ((source, command, length), g) in &groups {
        for (byte_index, f) in &g.matches {
            total += 1;
            if found.len() < 50 {
                let mut candidate = json!({"source":source,"length":length,"byte_index":byte_index,"format":f.name(),"frames_per_window":g.counts});
                if let Some(cmd) = command {
                    candidate["command"] = json!(format!("{cmd:02X}"));
                    candidate["frame_byte_index"] = json!(byte_index + 4);
                }
                found.push(candidate);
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
#[derive(uniffi::Record, Debug, serde::Serialize)]
pub struct CalendarStep {
    pub source: String,
    pub before: String,
    pub after: String,
    pub time: f64,
    pub gap_seconds: f64,
    pub shift_seconds: i64,
    pub frames_before: u32,
    pub frames_after: u32,
    pub marker: Option<u32>,
    pub marker_delta: Option<f64>,
}

// A clock correction would invalidate a single elapsed-time fit. Split only
// on large, tightly observed jumps, then require *every* run to pass the
// ordinary calendar test. Never stitch across malformed dates or short runs.
struct Stamp {
    time: f64,
    seconds: i64,
    text: String,
}

fn tracking(run: &[Stamp]) -> Option<(u32, u32, f64)> {
    let first = run.first()?;
    if run.len() < 11 || run.last()?.time - first.time < 10. {
        return None;
    }
    let mut advances = 0;
    let mut rollovers = 0;
    let mut drift = 0.0_f64;
    for pair in run.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if b.seconds < a.seconds || b.time < a.time {
            return None;
        }
        drift = drift.max(((b.seconds - first.seconds) as f64 - (b.time - first.time)).abs());
        if drift > 1.5 {
            return None;
        }
        advances += u32::from(b.seconds > a.seconds);
        rollovers += u32::from(a.seconds % 60 == 59 && b.seconds == a.seconds + 1);
    }
    (advances >= 10).then_some((advances, rollovers, drift))
}

fn steps(a: &mut Analysis, name: &str, values: &[Stamp]) {
    if values.len() < 22 || a.calendar_steps.len() >= 20 {
        return;
    }
    let mut cuts = vec![0];
    for (i, pair) in values.windows(2).enumerate() {
        let (prev, next) = (&pair[0], &pair[1]);
        let gap = next.time - prev.time;
        if !(0.0..=2.0).contains(&gap) {
            return;
        }
        if ((next.seconds - prev.seconds) as f64 - gap).abs() >= 30.0 {
            if gap == 0.0 || i + 1 - cuts.last().unwrap() < 11 {
                return;
            }
            cuts.push(i + 1);
        }
    }
    if cuts.len() < 2 {
        return;
    }
    cuts.push(values.len());
    if cuts
        .windows(2)
        .any(|w| tracking(&values[w[0]..w[1]]).is_none())
    {
        return;
    }
    for w in cuts.windows(3).take(20 - a.calendar_steps.len()) {
        let (before, after) = (&values[w[1] - 1], &values[w[1]]);
        let gap = after.time - before.time;
        let shift = ((after.seconds - before.seconds) as f64 - gap).round() as i64;
        let marker = a
            .markers
            .iter()
            .filter(|m| (after.time - m.time).abs() <= 2.)
            .min_by(|x, y| {
                (after.time - x.time)
                    .abs()
                    .total_cmp(&(after.time - y.time).abs())
            });
        a.events.push(format!("{:.6}  Calendar jump candidate · {name} · {} → {} · approx. {shift:+} s · cause unknown", after.time,before.text,after.text));
        a.calendar_steps.push(CalendarStep {
            source: name.into(),
            before: before.text.clone(),
            after: after.text.clone(),
            time: after.time,
            gap_seconds: gap,
            shift_seconds: shift,
            frames_before: (w[1] - w[0]) as u32,
            frames_after: (w[2] - w[1]) as u32,
            marker: marker.map(|m| m.number),
            marker_delta: marker.map(|m| after.time - m.time),
        });
    }
}

pub(super) fn detect(a: &mut Analysis) {
    if a.truncated || a.damaged != 0 || a.skipped != 0 {
        return;
    }
    let allow_steps = a.sequence_gaps == 0 && a.packets.windows(2).all(|w| w[0].time <= w[1].time);
    let mut groups = BTreeMap::<&str, Vec<&super::Packet>>::new();
    for p in &a.packets {
        if !p.source.starts_with("K-line ") {
            groups.entry(&p.source).or_default().push(p);
        }
    }
    let mut jumps = Vec::new();
    for (name, frames) in groups {
        if frames.len() < 11 {
            continue;
        }
        let Some(values) = frames
            .iter()
            .map(|p| {
                let (seconds, text) = calendar(&p.bytes)?;
                Some(Stamp {
                    time: p.time,
                    seconds,
                    text,
                })
            })
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let Some((advances, minute_rollovers, worst_drift_seconds)) = tracking(&values) else {
            if allow_steps && values.len() >= 22 {
                jumps.push((name.to_owned(), values));
            }
            continue;
        };
        if a.calendar_candidates.len() >= 20 {
            continue;
        }
        let first = values[0].text.clone();
        let last = values.last().unwrap().text.clone();
        a.events.push(format!(
            "Calendar candidate · {name} · {first} → {last} · time source and setting path unknown"
        ));
        a.calendar_candidates.push(CalendarCandidate {
            source: name.into(),
            first,
            last,
            frames: frames.len() as u32,
            advances,
            minute_rollovers,
            worst_drift_seconds,
        });
    }
    for (name, values) in jumps {
        steps(a, &name, &values);
    }
}
