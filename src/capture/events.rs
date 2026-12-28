//! Event-aligned evidence from an existing capture. A tool ID may be silent
//! outside each event, so require a different continuous ID on the same bus.
use super::{Analysis, Packet, display::assemble, time_evidence::patterns};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Trials<'a> = BTreeMap<&'static str, Vec<(&'a str, Vec<u8>)>>;
type Messages = Vec<(f64, Vec<u8>)>;
const LIMIT: usize = 20;

fn trials(obs: &[(f64, String)], radius: f64, clock: bool) -> Result<Trials<'_>, String> {
    let mut formats = Trials::new();
    let mut labels = BTreeSet::new();
    let mut minutes = BTreeSet::new();
    let mut last = None;
    let mut returned = false;
    let mut control = false;
    for (i, (t, label)) in obs.iter().enumerate() {
        if !(radius..1e11).contains(t) || (i > 0 && *t - radius <= obs[i - 1].0 + radius) {
            return Err("Use ordered, disjoint windows on the recording clock".into());
        }
        if label.is_empty() {
            control = true;
            continue;
        }
        let s = label.as_str();
        if clock {
            for (fmt, bytes) in patterns(s)? {
                formats.entry(fmt.name()).or_default().push((s, bytes));
            }
            minutes.insert(&s[3..]);
        } else {
            if !(3..=32).contains(&s.len())
                || s.trim() != s
                || !s.bytes().all(|b| (32..=126).contains(&b))
            {
                return Err("Use 3 to 32 printable ASCII characters without outer spaces".into());
            }
            formats
                .entry("ASCII")
                .or_default()
                .push((s, s.as_bytes().to_vec()));
        }
        returned |= !labels.insert(s) && last != Some(s);
        last = Some(s);
    }
    if !control
        || !returned
        || labels.len() < 3
        || (clock && minutes.len() < 3)
        || labels
            .iter()
            .zip(labels.iter().skip(1))
            .any(|(x, y)| y.starts_with(*x))
    {
        return Err("Include an empty control, three distinct values without full-label prefixes (three minute values for clock), and a return after another value".into());
    }
    for list in formats.values_mut() {
        list.sort_unstable();
        list.dedup();
    }
    Ok(formats)
}

// Require sustained independent activity across the entire span, including
// the boundaries. One source covering a gap on another bus is insufficient.
fn witnesses(a: &Analysis, start: f64, end: f64, max_gap: f64) -> Result<BTreeSet<&str>, String> {
    let mut last = BTreeMap::new();
    let mut continuous = BTreeSet::new();
    for p in &a.packets {
        if p.time < start - max_gap || p.time > end + max_gap {
            continue;
        }
        let prev = last.entry(p.source.as_str()).or_insert(None);
        if p.time <= start || prev.is_some_and(|t: f64| p.time - t <= max_gap + 1e-9) {
            *prev = Some(p.time);
            if p.time >= end {
                continuous.insert(p.source.as_str());
            }
        } else {
            *prev = None;
        }
        if last.len() > 8192 {
            return Err("Too many CAN sources".into());
        }
    }
    if continuous.is_empty() {
        return Err("No continuous CAN ID covers all event and control windows".into());
    }
    Ok(continuous)
}

#[derive(uniffi::Record)]
pub struct CanEventObservation {
    pub seconds: f64,
    pub value: String,
}

#[derive(uniffi::Record, serde::Serialize)]
pub struct CanEventWindow {
    pub messages: u32,
    pub matches: u32,
    pub first_seconds: Option<f64>,
}

#[derive(uniffi::Record, serde::Serialize)]
pub struct CanEventMatch {
    pub source: String,
    pub witness: String,
    pub transport: String,
    pub format: String,
    pub byte_index: u32,
    pub windows: Vec<CanEventWindow>,
}

#[derive(uniffi::Record, serde::Serialize, Default)]
pub struct CanEventReview {
    pub sources_compared: u32,
    pub total: u32,
    pub limit: u32,
    pub candidates: Vec<CanEventMatch>,
    pub max_witness_gap_ms: f64,
    pub warning: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

#[uniffi::export]
pub fn review_can_events(
    analysis: Analysis,
    observations: Vec<CanEventObservation>,
    radius_ms: u16,
    clock: bool,
) -> CanEventReview {
    let obs = observations
        .into_iter()
        .map(|o| (o.seconds, o.value))
        .collect::<Vec<_>>();
    compare(&analysis, &obs, radius_ms, clock).unwrap_or_else(|issue| CanEventReview {
        issue: Some(issue),
        ..Default::default()
    })
}

// Competing known values at the same offset veto a match. Do not mix
// encodings, sources, buses or reassembly hypotheses between observations.
fn evidence(
    messages: &[Messages],
    obs: &[(f64, String)],
    values: &[(&str, Vec<u8>)],
    offset: usize,
) -> Option<Vec<CanEventWindow>> {
    let mut rows = vec![];
    for (window, (_, wanted)) in messages.iter().zip(obs) {
        let mut count = 0;
        let mut first = None;
        for (t, b) in window {
            let Some(tail) = b.get(offset..) else {
                continue;
            };
            for (label, pattern) in values {
                if tail.starts_with(pattern) {
                    if label != wanted {
                        return None;
                    }
                    first.get_or_insert(*t);
                    count += 1;
                }
            }
        }
        if count == 0 && !wanted.is_empty() {
            return None;
        }
        rows.push(CanEventWindow {
            messages: window.len() as u32,
            matches: count,
            first_seconds: first,
        });
    }
    Some(rows)
}

pub fn match_events(
    a: &Analysis,
    obs: &[(f64, String)],
    radius_ms: u16,
    clock: bool,
) -> Result<Value, String> {
    let review = compare(a, obs, radius_ms, clock)?;
    serde_json::to_value(review).map_err(|e| e.to_string())
}

fn compare(
    a: &Analysis,
    obs: &[(f64, String)],
    radius_ms: u16,
    clock: bool,
) -> Result<CanEventReview, String> {
    if !(5..=16).contains(&obs.len()) || !(50..=2000).contains(&radius_ms) {
        return Err("Use 5 to 16 observations with radius_ms 50 to 2000".into());
    }
    let radius = f64::from(radius_ms) / 1000.;
    let formats = trials(obs, radius, clock)?;
    if a.truncated
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.skipped != 0
        || !matches!(a.clip_status.as_deref(), None | Some("elapsed" | "stopped"))
        || !(1..=super::timeline::MAX_FRAMES).contains(&a.packets.len())
        || a.packets.windows(2).any(|p| p[0].time > p[1].time)
        || a.packets.iter().any(|p| {
            !(0.0..1e11).contains(&p.time)
                || p.source.starts_with("csv")
                || p.source.starts_with("K-line ")
                || !p.source.contains(' ')
                || p.bytes.len() > 8
                || (p.description.is_some() && a.clip_status.is_none())
        })
    {
        return Err("Require a clean, ordered raw CAN log or completed recording".into());
    }
    let max_gap = (radius / 2.).min(0.05);
    let active = witnesses(
        a,
        obs[0].0 - radius,
        obs.last().unwrap().0 + radius,
        max_gap,
    )?;
    let mut groups = BTreeMap::<&str, Vec<Vec<&Packet>>>::new();
    for (i, (t, _)) in obs.iter().enumerate() {
        let start = a.packets.partition_point(|p| p.time < *t - radius);
        let end = a.packets.partition_point(|p| p.time <= *t + radius);
        for p in &a.packets[start..end] {
            groups
                .entry(&p.source)
                .or_insert_with(|| vec![vec![]; obs.len()])[i]
                .push(p);
        }
    }
    let mut candidates = vec![];
    let mut total = 0;
    let mut compared = 0;
    let first = obs.iter().position(|(_, s)| !s.is_empty()).unwrap();
    for (source, windows) in groups {
        if windows
            .iter()
            .zip(obs)
            .any(|(w, (_, s))| !s.is_empty() && w.is_empty())
        {
            continue;
        }
        let bus = source.split_once(' ').unwrap().0;
        let Some(witness) = active
            .iter()
            .find(|&&id| id != source && id.split_once(' ').unwrap().0 == bus)
        else {
            continue;
        };
        compared += 1;
        for transport in ["raw CAN", "ISO-TP hypothesis"] {
            let Some(messages): Option<Vec<Messages>> = windows
                .iter()
                .map(|w| {
                    if transport == "raw CAN" {
                        Some(w.iter().map(|p| (p.time, p.bytes.clone())).collect())
                    } else {
                        assemble(w)
                    }
                })
                .collect()
            else {
                continue;
            };
            for (format, values) in &formats {
                let target = &values.iter().find(|(s, _)| *s == obs[first].1).unwrap().1;
                let mut offsets = BTreeSet::new();
                for (_, bytes) in &messages[first] {
                    for (i, slice) in bytes.windows(target.len()).enumerate() {
                        if slice == target {
                            offsets.insert(i);
                        }
                    }
                }
                for offset in offsets {
                    if let Some(rows) = evidence(&messages, obs, values, offset) {
                        total += 1;
                        if candidates.len() < LIMIT {
                            candidates.push(CanEventMatch {
                                source: source.into(),
                                witness: (*witness).into(),
                                transport: transport.into(),
                                format: (*format).into(),
                                byte_index: offset as u32,
                                windows: rows,
                            });
                        }
                    }
                }
            }
        }
    }
    Ok(CanEventReview {
        sources_compared: compared,
        total,
        limit: LIMIT as u32,
        candidates,
        max_witness_gap_ms: max_gap * 1000.,
        warning: concat!(
            "Timing and byte coincidences only. Formats may overlap. Constant hours are untested. ",
            "Continuous traffic cannot rule out losses. No sender, direction, command or control ",
            "established. Never replay."
        )
        .into(),
        issue: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspect_log, match_display};
    use std::fmt::Write;

    fn observations(values: [&str; 5]) -> Vec<(f64, String)> {
        values
            .into_iter()
            .enumerate()
            .map(|(i, s)| ((i + 1) as f64, s.into()))
            .collect()
    }
    fn capture(values: [&str; 5]) -> String {
        let mut text = String::new();
        for n in 0..=300 {
            let time = n as f64 / 50.;
            writeln!(text, "({time}) hs0 111#00").unwrap();
            if n > 0 && n <= 250 && n % 50 == 0 {
                let v = values[n / 50 - 1];
                if !v.is_empty() {
                    writeln!(text, "({time}) hs0 123#{v}").unwrap();
                }
            }
        }
        text
    }
    #[test]
    fn one_shot_and_mixed_traffic_with_a_silent_control() {
        let labels = observations(["", "ONE", "TWO", "SIX", "ONE"]);
        let text = capture(["", "414F4E45", "4154574F", "41534958", "414F4E45"])
            .replace("(3) hs0 111#00", "(3) hs0 111#00\n(3) hs0 123#41424344");
        let a = inspect_log(text.clone(), true);
        assert_eq!(match_display(&a, &labels, 100).unwrap()["total"], 0);
        let compare = |s: String| match_events(&inspect_log(s, true), &labels, 100, false).unwrap();
        let r = compare(text.clone());
        assert_eq!(r["total"], 1);
        let hit = &r["candidates"][0];
        assert_eq!(hit["byte_index"], 1);
        assert_eq!(hit["witness"], "hs0 111");
        let inputs = labels
            .iter()
            .map(|(t, s)| CanEventObservation {
                seconds: *t,
                value: s.clone(),
            })
            .collect();
        let native = review_can_events(a, inputs, 100, false);
        assert!(native.issue.is_none());
        assert_eq!(serde_json::to_value(native).unwrap(), r);
        assert_eq!(hit["windows"][0]["messages"], 0);
        assert_eq!(hit["windows"][2]["messages"], 2);
        assert_eq!(hit["windows"][2]["first_seconds"], 3.);
        for bad in [
            text.replace("(1) hs0 111#00", "(1) hs0 111#00\n(1) hs0 123#4154574F"),
            text.replace("123#41424344", "123#414F4E45"),
            text.replace("hs0 111", "ms0 111"),
            text.replace("hs0 123#41534958", "ms0 123#41534958"),
            text.replace("123#41534958", "00000123#41534958"),
            text.replace("(5) hs0 123#414F4E45", "(5) hs0 123#41424344"),
        ] {
            assert_eq!(compare(bad)["total"], 0);
        }
    }
    #[test]
    fn no_partial_or_sparse_activity() {
        let labels = observations(["", "ONE", "TWO", "SIX", "ONE"]);
        let text = capture(["", "414F4E45", "4154574F", "41534958", "414F4E45"]);
        for bad in [
            text.lines()
                .filter(|l| !l.contains("111#"))
                .collect::<Vec<_>>()
                .join("\n"),
            text.replace("(1.5) hs0 111#00\n(1.52) hs0 111#00\n", ""),
            text.replace("(1) hs0", "(9) hs0"),
            format!("{text}bad\n"),
        ] {
            assert!(match_events(&inspect_log(bad, true), &labels, 100, false).is_err());
        }
        let mut a = inspect_log(text, true);
        a.sequence_gaps = 1;
        assert!(match_events(&a, &labels, 100, false).is_err());
        a.sequence_gaps = 0;
        a.truncated = true;
        assert!(match_events(&a, &labels, 100, false).is_err());
        a.truncated = false;
        a.clip_status = Some("partial".into());
        assert!(match_events(&a, &labels, 100, false).is_err());
    }
    #[test]
    fn complete_segmented_labels_and_invalid_sequence() {
        let labels = observations(["", "ABCDEFONE", "ABCDEFTWO", "ABCDEFSIX", "ABCDEFONE"]);
        let text = capture([
            "",
            "1009414243444546\n(2.01) hs0 123#214F4E45",
            "1009414243444546\n(3.01) hs0 123#2154574F",
            "1009414243444546\n(4.01) hs0 123#21534958",
            "1009414243444546\n(5.01) hs0 123#214F4E45",
        ]);
        let compare = |s: String| match_events(&inspect_log(s, true), &labels, 100, false).unwrap();
        let r = compare(text.clone());
        assert_eq!(r["total"], 1);
        assert_eq!(r["candidates"][0]["transport"], "ISO-TP hypothesis");
        assert_eq!(r["candidates"][0]["windows"][1]["first_seconds"], 2.01);
        assert_eq!(compare(text.replace("2154574F", "2254574F"))["total"], 0);
    }
    #[test]
    fn clock_matches_require_a_return_and_consistent_encoding() {
        let labels = observations(["", "19:32", "21:44", "23:55", "19:32"]);
        let text = capture(["", "AA1320", "AA152C", "AA1737", "AA1320"]);
        let compare = |s: String| match_events(&inspect_log(s, true), &labels, 100, true).unwrap();
        let r = compare(text.clone());
        assert_eq!(r["total"], 1);
        assert_eq!(r["candidates"][0]["format"], "binary HM");
        assert_eq!(compare(text.replace("AA152C", "AA2144"))["total"], 0);
        for values in [
            ["19:55", "19:32", "21:44", "23:55", "19:32"],
            ["", "19:32", "21:44", "23:55", "19:45"],
            ["", "19:32", "21:32", "23:55", "19:32"],
            ["", "19:32", "21:44", "24:55", "19:32"],
        ] {
            assert!(
                match_events(
                    &inspect_log(text.clone(), true),
                    &observations(values),
                    100,
                    true
                )
                .is_err()
            );
        }
    }
}
