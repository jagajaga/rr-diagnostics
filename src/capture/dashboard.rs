//! Offline timing evidence. Marker times use the next adapter frame, so USB
//! buffering and operator reaction time can move the apparent edge. No frame
//! is interpreted as a display command or as the current time of day.
mod minute;
use crate::wire::listen;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct DashboardEvidence {
    pub markers: u32,
    pub frames: u32,
    pub lines: Vec<String>,
}

struct Sample {
    time: f64,
    data: [u8; 8],
    size: usize,
}

#[derive(Default)]
struct Recording {
    frames: u32,
    first: f64,
    last: f64,
    marks: Vec<f64>,
    sources: BTreeMap<String, Vec<Sample>>,
}

const HS: &str = "hs0 17F5FFF0";
const MS: &str = "ms0 17DC2080";

impl Recording {
    fn push(&mut self, line: &str, dashboard: bool) -> Option<u32> {
        let (time, source, bytes) = super::parse(line)?;
        if time < self.last || self.frames >= 50_000 {
            return None;
        }
        if self.frames == 0 {
            self.first = time;
        }
        self.frames += 1;
        self.last = time;
        let (bus, id) = source.split_once(' ')?;
        if dashboard && (bus != "ms0" || id.len() != 8) {
            return None;
        }
        let id = u32::from_str_radix(id, 16).ok()?;
        if dashboard || source == HS || source == MS {
            let mut data = [0; 8];
            data[..bytes.len()].copy_from_slice(&bytes);
            self.sources.entry(source).or_default().push(Sample {
                time,
                data,
                size: bytes.len(),
            });
            if self.sources.len() > 256 {
                return None;
            }
        }
        Some(id)
    }

    // Only compare marks on the ordered 90-window format. Recorded counts
    // are consistency checks, not independent proof of a genuine capture.
    fn marked(&mut self, mut lines: std::str::Lines<'_>) -> Option<()> {
        let mut baseline = BTreeSet::new();
        let mut pending = false;
        for i in 1..=90 {
            let label = format!("{i}/90 · 29-bit");
            if lines.next()? != format!("# window {label}") {
                return None;
            }
            let initial = self.frames;
            let mut ids = BTreeSet::new();
            loop {
                let line = lines.next()?;
                if line.starts_with("# observed ") {
                    let count = self.frames - initial;
                    let n = ids.len();
                    let difference = if i == 1 {
                        baseline = ids.clone();
                        "First window for this format".into()
                    } else {
                        listen::changes(&ids, &baseline)
                    };
                    if count == 0
                        || line
                            != format!(
                                "# observed {label} · {count} frames · {n} IDs · 0 excluded · {difference}"
                            )
                    {
                        return None;
                    }
                    break;
                } else if line.starts_with("# display-mark ") {
                    let n = self.marks.len() + 1;
                    if pending || n > 32 || line != format!("# display-mark {n}") {
                        return None;
                    }
                    pending = true;
                } else {
                    ids.insert(self.push(line, true)?);
                    if pending {
                        self.marks.push(self.last);
                        pending = false;
                    }
                }
            }
        }
        if pending
            || !(175.0..=185.0).contains(&(self.last - self.first))
            || lines.next()? != "# result Dashboard recording complete · 90 windows · MS-CAN"
        {
            return None;
        }
        if let Some(line) = lines.next()
            && (!line.starts_with("# result Connector indications · samples ")
                || !line.ends_with(" mV · unverified adapter readings")
                || lines.next().is_some())
        {
            return None;
        }
        Some(())
    }

    fn continuous(&self, samples: &[Sample], max_gap: f64) -> bool {
        let first = &samples[0];
        first.time - self.first <= max_gap
            && self.last - samples.last().unwrap().time <= max_gap
            && samples
                .windows(2)
                .all(|w| w[1].size == first.size && w[1].time - w[0].time <= max_gap)
    }

    fn compare(&self, out: &mut Vec<String>) {
        if self.marks.is_empty() {
            out.push("No display changes marked. Page comparison skipped.".into());
            return;
        }
        if self.marks.len() < 3
            || self.marks[0] - self.first < 3.
            || self.last - self.marks.last().unwrap() < 3.
            || self.marks.windows(2).any(|w| w[1] - w[0] < 6.)
        {
            out.push(
                "Mark at least three changes, six seconds apart and three seconds from each end."
                    .into(),
            );
            return;
        }
        let mut compared = 0;
        let mut matches = 0;
        let mut extra = Vec::new();
        let coverage = self
            .sources
            .values()
            .any(|rows| self.continuous(rows, 0.35));
        for (source, samples) in &self.sources {
            if !self.continuous(samples, 0.35) {
                // A separate steady sender must cover the quiet intervals.
                if coverage && self.only_at_marks(samples) && extra.len() < 4 {
                    extra.push(format!(
                        "{source} · {} frames only near the marks, present at every mark",
                        samples.len()
                    ));
                }
                continue;
            }
            compared += 1;
            let mut near = vec![0u64; self.marks.len()];
            let mut multiple = 0;
            let mut elsewhere = 0;
            let mut idx = 0;
            for pair in samples.windows(2) {
                let t = pair[1].time;
                while idx < near.len() && t > self.marks[idx] + 1. {
                    idx += 1;
                }
                let changed = u64::from_le_bytes(pair[1].data) ^ u64::from_le_bytes(pair[0].data);
                if idx < near.len() && t >= self.marks[idx] - 1. {
                    multiple |= near[idx] & changed;
                    near[idx] |= changed;
                } else {
                    elsewhere |= changed;
                }
            }
            // Compare stable states on either side of the event windows.
            // A sequence such as 0,1,2,0 has no single bit in every edge.
            if extra.len() < 4 {
                let mut state = vec![u64::from_le_bytes(samples[0].data)];
                for mark in &self.marks {
                    let after = samples.partition_point(|s| s.time <= mark + 1.);
                    state.push(u64::from_le_bytes(samples[after].data));
                }
                let deltas: Vec<_> = state
                    .windows(2)
                    .map(|w| (w[1] ^ w[0]) & !elsewhere)
                    .collect();

                let mut seen = BTreeSet::new();
                // Require a return, and reject one-off state bits. A bit must
                // have changed at least twice to support a cycle.
                let repeated = deltas
                    .iter()
                    .fold((0, 0), |(once, twice), d| (once | d, twice | (once & d)))
                    .1;
                for v in &state {
                    seen.insert(v & repeated);
                }
                if seen.len() >= 3
                    && seen.len() < state.len()
                    && deltas.iter().all(|d| d & repeated != 0)
                    && deltas.iter().fold(repeated, |m, d| m & d) == 0
                {
                    let bytes = repeated
                        .to_le_bytes()
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| **m != 0)
                        .map(|(i, m)| format!("byte {i} mask {m:02X}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    extra.push(format!(
                        "{source} · {} stable patterns with a return · {bytes}",
                        seen.len()
                    ));
                }
            }
            let mut bits = near
                .into_iter()
                .fold(!elsewhere, |mask, changes| mask & changes);
            while bits != 0 {
                let bit = bits.trailing_zeros();
                bits &= bits - 1;
                matches += 1;
                if matches <= 8 {
                    let shape = if multiple & (1u64 << bit) == 0 {
                        let start = (u64::from_le_bytes(samples[0].data) >> bit) & 1;
                        format!("one edge per mark, starts at {start}")
                    } else {
                        "multiple edges at one or more marks".to_owned()
                    };
                    out.push(format!(
                        "{source} · byte {} bit {} · changed only near all {} marks · {shape}",
                        bit / 8,
                        bit % 8,
                        self.marks.len()
                    ));
                }
            }
        }
        let unit = if matches == 1 { "bit" } else { "bits" };
        out.push(format!("{compared} continuous IDs · {matches} {unit} changed within 1 s of every mark and never elsewhere."));
        if matches > 0 || !extra.is_empty() {
            out.extend(extra);
            out.push("Up to eight bits and four other patterns shown. Bytes and bits start at zero, least significant bit first. Timing alone cannot identify a display signal.".into());
        }
    }

    fn only_at_marks(&self, samples: &[Sample]) -> bool {
        let mut rest = samples;
        for mark in &self.marks {
            if rest.is_empty() || rest[0].time < mark - 1. {
                return false;
            }
            let n = rest.partition_point(|s| s.time <= mark + 1.);
            if n == 0 {
                return false;
            }
            rest = &rest[n..];
        }
        rest.is_empty()
    }
}

fn counter(source: &str, samples: &[Sample]) -> Option<String> {
    let ticks = |s: &Sample| u32::from_be_bytes(s.data[1..5].try_into().unwrap());
    let first = samples.first()?;
    let last = samples.last()?;
    let span = last.time - first.time;
    let size = if source == HS { 7 } else { 8 };
    if span < 3.
        || samples.len() < 6
        || samples.iter().any(|s| {
            let elapsed = s.time - first.time;
            s.size != size
                || (f64::from(ticks(s).wrapping_sub(ticks(first))) - 10. * elapsed).abs() > 2.
        })
        || samples
            .windows(2)
            .any(|w| w[1].time - w[0].time > 1. || ticks(&w[1]).wrapping_sub(ticks(&w[0])) > 12)
    {
        return None;
    }
    let rate = f64::from(ticks(last).wrapping_sub(ticks(first))) / span;
    Some(format!(
        "{source} · counter candidate {rate:.2} ticks/s over {span:.1} s · time of day unknown"
    ))
}

pub fn dashboard_evidence(log: &str) -> Option<DashboardEvidence> {
    if log.len() > 8 * 1024 * 1024 || log.lines().take(100001).count() > 100000 {
        return None;
    }
    let mut r = Recording::default();
    let mut lines = log.lines();
    let header = lines.next()?;
    let dashboard = header == listen::DASHBOARD_HEADER;
    if dashboard {
        r.marked(lines)?;
    } else {
        for line in log.lines() {
            if header == listen::HEADER && line.starts_with("# ") {
                if line.contains("Incomplete")
                    || line.contains("Cleanup")
                    || line.starts_with("# display-mark")
                {
                    return None;
                }
                continue;
            }
            r.push(line, false)?;
        }
    }
    let mut evidence = DashboardEvidence {
        markers: r.marks.len() as u32,
        frames: r.frames,
        lines: Vec::new(),
    };
    for source in [MS, HS] {
        if let Some(samples) = r.sources.get(source)
            && let Some(line) = counter(source, samples)
        {
            evidence.lines.push(line);
        }
    }
    if dashboard {
        r.minute_search(&mut evidence.lines);
        r.compare(&mut evidence.lines);
    }
    (!evidence.lines.is_empty()).then_some(evidence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    fn recording(marks: &[usize]) -> String {
        let mut s = format!("{}\n", listen::DASHBOARD_HEADER);
        let mut page = 0u8;
        let mut n = 0;
        for i in 1..=90 {
            writeln!(s, "# window {i}/90 · 29-bit").unwrap();
            for j in (i - 1) * 20..i * 20 {
                if marks.contains(&j) {
                    n += 1;
                    writeln!(s, "# display-mark {n}").unwrap();
                    page ^= 2;
                }
                // Bit 0 changes throughout the recording. Only bit 1
                // changes exclusively around the marked observations.
                let value = page | (j & 1) as u8;
                writeln!(s, "({}.{}) ms0 01234567#FA{value:02X}", j / 10, j % 10).unwrap();
            }
            let diff = if i == 1 {
                "First window for this format"
            } else {
                "added 0 [] · absent 0 []"
            };
            writeln!(
                s,
                "# observed {i}/90 · 29-bit · 20 frames · 1 IDs · 0 excluded · {diff}"
            )
            .unwrap();
        }
        s.push_str("# result Dashboard recording complete · 90 windows · MS-CAN\n# result Connector indications · samples 1 · min 12345 mV · max 12345 mV · unverified adapter readings\n");
        s
    }

    #[test]
    fn compares_repeated_markers_and_excludes_background_changes() {
        let log = recording(&[151, 429, 1228]);
        let raw = crate::inspect_log(log.clone(), true);
        let result = &crate::summary(&raw)["dashboard_evidence"];
        assert_eq!(result["markers"], 3);
        assert_eq!(result["frames"], 1800);
        let lines = result["lines"].to_string();
        assert!(lines.contains("ms0 01234567 · byte 1 bit 1"), "{lines}");
        assert!(!lines.contains("byte 1 bit 0") && !lines.contains("FA03"));
        assert!(lines.contains("one edge per mark, starts at 0"));
        let pulse = log.replace("(15.2) ms0 01234567#FA02", "(15.2) ms0 01234567#FA00");
        assert!(
            dashboard_evidence(&pulse)
                .unwrap()
                .lines
                .join(" ")
                .contains("multiple edges")
        );
        let wrong_mode = crate::analyze(log);
        assert!(wrong_mode.dashboard_evidence.is_none() && wrong_mode.truncated);
        assert!(
            crate::summary(&wrong_mode)
                .get("dashboard_evidence")
                .is_none()
        );
    }

    #[test]
    fn compares_a_cycle_without_a_common_bit_and_rejects_background_noise() {
        let mut r = Recording::default();
        for j in 0..1800 {
            let code = [0u8, 1, 2, 0][(j + 400) / 600] | ((j % 2) as u8) << 6;
            r.push(
                &format!("({}.{}) ms0 01234567#{code:02X}", j / 10, j % 10),
                true,
            )
            .unwrap();
        }
        r.marks = vec![20., 80., 140.];
        let mut lines = vec![];
        r.compare(&mut lines);
        let text = lines.join(" ");
        assert!(
            text.contains("3 stable patterns with a return · byte 0 mask 03")
                && text.contains("0 bits changed"),
            "{text}"
        );
        r.sources.values_mut().next().unwrap()[400].data[0] ^= 1;
        lines.clear();
        r.compare(&mut lines);
        assert!(!lines.join(" ").contains("stable patterns"));
    }

    #[test]
    fn requires_a_quiet_background_and_an_independent_steady_source_for_bursts() {
        for (events, steady, expected) in [
            (vec![15., 43., 123.], true, true),
            (vec![15., 43., 123.], false, false),
            (vec![15., 43., 123., 125.], true, false),
            (vec![15., 123.], true, false),
        ] {
            let mut r = Recording::default();
            let log = recording(&[151, 429, 1228]);
            let mut body = log.lines();
            body.next();
            r.marked(body).unwrap();
            if !steady {
                r.sources.clear();
            }
            r.sources.insert(
                "ms0 01234568".into(),
                events
                    .into_iter()
                    .map(|time| Sample {
                        time,
                        data: [0; 8],
                        size: 1,
                    })
                    .collect(),
            );
            let mut lines = vec![];
            r.compare(&mut lines);
            assert_eq!(lines.join(" ").contains("frames only near"), expected);
        }
    }

    #[test]
    fn no_marks_needed_for_minute_search_in_mcp() {
        let log = recording(&[]);
        let r = crate::inspect_log(log.clone(), true);
        let lines = crate::summary(&r)["dashboard_evidence"]["lines"].to_string();
        assert!(
            lines.contains("Minute search · 1 ID checked")
                && lines.contains("Page comparison skipped."),
            "{lines}"
        );
        assert!(dashboard_evidence(&log.replace("90 windows", "89 windows")).is_none());
    }

    #[test]
    fn vetoes_an_edge_outside_marked_time_or_insufficient_spacing() {
        let s = recording(&[151, 429, 1228]);
        for bad in [
            s.replacen("#FA01", "#FA03", 1),
            s.replacen("#FA01", "#FA0100", 1),
            recording(&[151, 429]),
            recording(&[151, 158, 429]),
            recording(&[1, 151, 429]),
            recording(&[151, 429, 1799]),
        ] {
            let r = dashboard_evidence(&bad).unwrap();
            assert!(
                r.lines.iter().all(|l| !l.contains("byte 1 bit 1")),
                "{:?}",
                r.lines
            );
        }
    }

    #[test]
    fn rejects_incomplete_malformed_or_spliced_windows() {
        let s = recording(&[151, 429, 1228]);
        for bad in [
            s.split("# result").next().unwrap().to_string(),
            s.replace("Dashboard recording complete", "Incomplete session"),
            s.replacen("0 excluded", "1 excluded", 1),
            s.replacen("20 frames", "21 frames", 1),
            s.replacen("1 IDs", "2 IDs", 1),
            s.replacen("2/90", "3/90", 1),
            s.replace("# display-mark 2", "# display-mark 1"),
            s.replace("# display-mark 3", "# display-mark 4"),
            s.replacen("(0.2)", "(0.0)", 1),
            s.replacen("ms0", "hs0", 1),
            s.replacen("01234567", "123", 1),
            s.replacen("FA01", "FA0", 1),
            format!("{s}# result Incomplete session\n"),
            format!("{s}(180.0) ms0 01234567#FA01\n"),
            recording(&(0..33).collect::<Vec<_>>()),
        ] {
            assert_ne!(bad, s);
            assert!(dashboard_evidence(&bad).is_none());
        }
    }

    #[test]
    fn records_relative_rate_and_rejects_jumps_wrong_bus_or_size() {
        for (src, tail) in [(HS, "0000"), (MS, "000000")] {
            let mut s = String::new();
            for i in 0..=8 {
                let v = u32::MAX.wrapping_sub(19).wrapping_add(i * 5);
                writeln!(s, "({:.2}) {src}#00{v:08X}{tail}", f64::from(i) * 0.5).unwrap();
            }
            let raw = crate::inspect_log(s.clone(), true);
            let e = raw.dashboard_evidence.unwrap();
            assert_eq!(e.frames, 9);
            assert!(e.lines[0].contains("10.00 ticks/s"));
            assert!(dashboard_evidence(&format!("{}\n{s}", listen::HEADER)).is_some());
            for bad in [
                s.replace(src, "can0 17DC2080"),
                s.replace("00000000", "01234567"),
                s.replacen("#00", "#", 1),
                s.replacen("(1.00)", "(3.50)", 1),
                format!("{}\n{s}# result Incomplete session\n", listen::HEADER),
            ] {
                assert_ne!(bad, s);
                assert!(dashboard_evidence(&bad).is_none());
            }
        }
    }
}
