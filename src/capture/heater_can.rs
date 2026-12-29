//! Offline evidence only. Shapes observed in TERRANZ/l322FBHMonitor at
//! 61aebe29bad2ae7d113c274dc76019fa5395c731, tools/captures, 2010 L322.
//! No transmission, identification, percentage scaling or heater-state rule.
use super::{Analysis, Reading};
use std::collections::BTreeMap;

#[derive(Debug, Default, uniffi::Record, serde::Serialize)]
pub struct HeaterTrace {
    pub source: String,
    pub requests: u32,
    pub replies: u32,
    pub paired: u32,
    pub fan_count: u32,
    pub status_count: u32,
    pub conflicts: u32,
    pub monitor_high: u32,
    pub sdd_high: u32,
}

#[derive(Default)]
struct Channel {
    trace: HeaterTrace,
    pending: Option<(u16, usize)>,
    previous_request: [Option<usize>; 3],
}

const FAN: u16 = 0x982f;
const COUNTER: u16 = 0x9831;
const STATUS: u16 = 0x9a06;

pub(super) fn detect(log: &str, a: &mut Analysis) {
    if a.truncated || a.damaged != 0 || a.skipped != 0 {
        return;
    }
    let mut lines = log.lines();
    let logger = lines.next() == Some("epoch,seq,ms,id,dlc,data");
    // Only the logger CSV pads all IDs regardless of identifier width.
    let (request, reply) = if logger {
        ("00000733", "0000073B")
    } else {
        ("733", "73B")
    };
    let mut channels = BTreeMap::<&str, Channel>::new();
    let mut previous = None::<(u32, u32)>;
    // Only requests at or after this packet index may be matched. A gap
    // invalidates every channel, even with repeated or reset timestamps.
    let mut segment = 0;
    for (i, p) in a.packets.iter().enumerate() {
        // For this undamaged CSV there is exactly one packet per data row.
        // Honor gaps anywhere between the two frames, even on unrelated IDs.
        if logger {
            let Some(line) = lines.next() else { return };
            let mut columns = line.split(',');
            let Some(epoch) = columns.next().and_then(|v| v.parse::<u32>().ok()) else {
                return;
            };
            let Some(seq) = columns.next().and_then(|v| v.parse::<u32>().ok()) else {
                return;
            };
            if previous.is_some_and(|(old, n)| old != epoch || n.wrapping_add(1) != seq) {
                segment = i;
            }
            previous = Some((epoch, seq));
        }
        if i > 0 && p.time < a.packets[i - 1].time {
            segment = i;
        }
        let Some((bus, id)) = p.source.split_once(' ') else {
            continue;
        };
        if bus.eq_ignore_ascii_case("hs0") || (id != request && id != reply) {
            continue;
        }
        let ch = channels.entry(bus).or_default();
        // An intervening request, malformed response or negative response on
        // these IDs consumes the previous opportunity. Never reuse a request.
        let pending = ch.pending.take();
        let [len, service, hi, lo, x, y, z, w] = p.bytes.as_slice() else {
            continue;
        };
        let did = u16::from_be_bytes([*hi, *lo]);
        if !matches!(did, FAN | COUNTER | STATUS) {
            continue;
        }
        if id == request {
            if (*len, *service, *x, *y, *z, *w) == (3, 0x22, 0, 0, 0, 0) {
                ch.trace.requests += 1;
                let slot = match did {
                    FAN => 0,
                    COUNTER => 1,
                    _ => 2,
                };
                let earlier = ch.previous_request[slot].replace(i);
                if !earlier.is_some_and(|j| j >= segment && p.time <= a.packets[j].time + 0.250) {
                    ch.pending = Some((did, i));
                }
            }
            continue;
        }
        // 9A06 is four data bytes. The last two were zero throughout
        // this reference. Do not silently drop unfamiliar fields.
        if *service != 0x62
            || *z != 0
            || *w != 0
            || (if did == STATUS {
                *len != 7
            } else {
                *len != 4 || *y != 0
            })
        {
            continue;
        }
        let trace = &mut ch.trace;
        trace.replies += 1;
        let monitor = (*x >> 4) & 1;
        let sdd = (*y >> 4) & 1;
        if did == FAN {
            trace.fan_count += 1;
        } else if did == STATUS {
            trace.status_count += 1;
            trace.monitor_high += u32::from(monitor);
            trace.sdd_high += u32::from(sdd);
            trace.conflicts += u32::from(monitor != sdd);
        }
        let Some((asked, j)) = pending else { continue };
        if asked != did
            || j < segment
            || p.time <= a.packets[j].time
            || p.time > a.packets[j].time + 0.250
        {
            continue;
        }
        trace.paired += 1;
        if trace.source.is_empty() {
            trace.source = p.source.clone();
        }
        let mut sample = |signal: &str, value: u16| {
            a.samples.push(Reading {
                state: None,
                source: p.source.clone(),
                time: p.time,
                signal: signal.into(),
                value: f64::from(value),
            });
        };
        match did {
            FAN => sample("FBH candidate · 982F fan raw", u16::from(*x)),
            COUNTER => sample("FBH candidate · 9831 raw", u16::from(*x)),
            STATUS => {
                sample(
                    "FBH candidate · 9A06 first word raw",
                    u16::from_be_bytes([*x, *y]),
                );
                sample("FBH candidate · 9A06 monitor bit", u16::from(monitor));
                sample("FBH candidate · 9A06 SDD bit", u16::from(sdd));
            }
            _ => unreachable!(),
        }
    }
    a.heater_traces.extend(
        channels
            .into_values()
            .map(|ch| ch.trace)
            .filter(|trace| trace.paired > 0),
    );
}

#[cfg(test)]
mod tests {
    use crate::inspect_log;

    const PAIR: &str = "(1) ms0 733#03229A0600000000\n(1.02) ms0 73B#07629A0664F00000";
    const CSV: &str = "epoch,seq,ms,id,dlc,data\n0,8,50,00000733,8,0322982F00000000\n0,9,50,00000001,0,\n0,10,51,0000073B,8,0462982FC5000000";
    #[test]
    fn matched_only_series_and_unmatched_totals() {
        let log = format!(
            "{PAIR}\n(1.03) ms0 73B#07629A0674F00000\n(1.1) ms0 733#0322983100000000\n(1.35) ms0 73B#046298310C000000"
        );
        let a = inspect_log(log, true);
        let t = &a.heater_traces[0];
        assert_eq!(
            (t.requests, t.replies, t.paired, t.status_count),
            (2, 3, 2, 2)
        );
        assert_eq!((t.monitor_high, t.sdd_high, t.conflicts), (1, 2, 1));
        assert_eq!(
            a.samples.iter().map(|r| r.value).collect::<Vec<_>>(),
            [0x64F0 as f64, 0., 1., 12.]
        );
        assert!(a.faults.is_empty() && a.uds_sources.is_empty());
        assert!(inspect_log(PAIR.into(), false).heater_traces.is_empty());
    }
    #[test]
    fn excludes_bad_pairs() {
        for log in [
            PAIR.replace("ms0", "hs0"),
            PAIR.replace("ms0 73B", "ms1 73B"),
            PAIR.replace(" 73B#", " 0000073B#"),
            PAIR.replace(" 733#", " 00000733#"),
            PAIR.replace("1.02", "1.251"),
            PAIR.replace("1.02", "0.99"),
            PAIR.replace("0762", "0462"),
            PAIR.replace("0322", "032E"),
            PAIR.replace("64F00000", "64F0"),
            PAIR.replace("64F00000", "64F00001"),
            PAIR.replace("229A06", "22982F"),
            PAIR.replace("(1.02)", "(1.01) ms0 73B#037F223100000000\n(1.02)"),
            PAIR.replace("(1.02)", "(1.01) ms0 733#03229A0600000000\n(1.02)"),
            CSV.replace("0,9,50", "0,18,50"),
            CSV.replace("0,10,51", "1,10,51"),
            CSV.replace("0,10,51", "0,10,50"),
            CSV.replace("0,9,50", "0,9,49"),
            "(1) ms0 73B#07629A0664F00000".into(),
        ] {
            let a = inspect_log(log.clone(), true);
            assert!(a.samples.is_empty() && a.heater_traces.is_empty(), "{log}");
        }
    }
    #[test]
    fn logger_padded_identifiers_and_mongoose_raw_width() {
        let a = inspect_log(CSV.into(), true);
        assert_eq!(
            (a.heater_traces[0].fan_count, a.samples[0].value),
            (1, 197.)
        );
        assert_eq!(a.heater_traces[0].source, "csv0 0000073B");
        let clip = format!(
            "{}\n100000,1,ms0,733,00000000,03229A0600000000\n110000,,mark,1,,\n120000,2,ms0,73B,00000000,07629A0664F00000\n200000,,end,elapsed,,",
            super::super::timeline::HEADER
        );
        assert_eq!(inspect_log(clip.clone(), true).heater_traces[0].paired, 1);
        assert!(
            inspect_log(clip.replace("elapsed", "partial"), true)
                .heater_traces
                .is_empty()
        );
        assert!(
            inspect_log(clip.replace("73B,00000000", "0000073B,00000100"), true)
                .heater_traces
                .is_empty()
        );
    }
    #[test]
    #[ignore = "requires both original TERRANZ capture files"]
    fn terranz_recordings() {
        let load = |name: &str| {
            inspect_log(
                std::fs::read_to_string(std::env::var(name).unwrap()).unwrap(),
                true,
            )
        };
        let a = load("RR_2010_CSV");
        assert_eq!(a.heater_traces.len(), 1);
        let t = &a.heater_traces[0];
        assert_eq!((t.requests, t.replies, t.paired), (379, 382, 313));
        assert_eq!(
            (
                t.fan_count,
                t.status_count,
                t.monitor_high,
                t.sdd_high,
                t.conflicts
            ),
            (125, 128, 65, 93, 28)
        );
        assert_eq!(a.samples.len(), 527);
        assert_eq!(
            a.samples
                .iter()
                .filter(|v| v.signal.contains("982F"))
                .count(),
            94
        );
        assert_eq!(
            a.samples
                .iter()
                .filter(|v| v.signal.contains("9831"))
                .count(),
            112
        );
        let quiet = load("RR_2010_CONTROL");
        assert_eq!(quiet.packets.len(), 56435);
        assert!(quiet.heater_traces.is_empty() && quiet.samples.is_empty());
    }
}
