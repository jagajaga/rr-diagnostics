//! SAE J1979 (May 2007), tables B2, B36–37, B46 and B58–59.
//! Keep each responder independent. Completion is not a test result.
#[derive(Debug, Default, serde::Serialize, uniffi::Record)]
pub struct ReadinessSource {
    pub source: String,
    pub mil: Option<bool>,
    pub dtc_count: Option<u8>,
    pub family: String,
    pub since_clear: Vec<String>,
    pub this_cycle: Vec<String>,
    pub warm_ups: Option<u8>,
    pub distance_km: Option<u16>,
    pub mil_minutes: Option<u16>,
    pub clear_minutes: Option<u16>,
    pub notes: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Raw {
    since: Option<[u8; 4]>,
    cycle: Option<[u8; 4]>,
    values: ReadinessSource,
}

const COMMON: [&str; 3] = ["Misfire", "Fuel system", "Comprehensive components"];
const SPARK: [&str; 8] = [
    "Catalyst",
    "Heated catalyst",
    "Evaporative system",
    "Secondary air",
    "",
    "Oxygen sensor",
    "Oxygen sensor heater",
    "EGR or VVT",
];
const DIESEL: [&str; 8] = [
    "NMHC catalyst",
    "NOx aftertreatment",
    "",
    "Boost pressure",
    "",
    "Exhaust gas sensor",
    "Particulate filter",
    "EGR or VVT",
];

impl Raw {
    // The transport has already enforced a single window per PID per address.
    pub(crate) fn record(&mut self, pid: u8, data: &[u8]) -> Result<(), String> {
        match (pid, data) {
            (1, [a, b, c, d]) => self.since = Some([*a, *b, *c, *d]),
            (0x41, [a, b, c, d]) => self.cycle = Some([*a, *b, *c, *d]),
            (0x30, [a]) => self.values.warm_ups = Some(*a),
            (0x31, [a, b]) => self.values.distance_km = Some(u16::from_be_bytes([*a, *b])),
            (0x4d, [a, b]) => self.values.mil_minutes = Some(u16::from_be_bytes([*a, *b])),
            (0x4e, [a, b]) => self.values.clear_minutes = Some(u16::from_be_bytes([*a, *b])),
            _ => return Err(format!("Invalid readiness PID {pid:02X} or data length")),
        }
        Ok(())
    }

    pub(crate) fn describe(self, address: u8) -> ReadinessSource {
        let mut out = self.values;
        out.source = format!("hs0 18DAF1{address:02X}");
        out.family = "Unknown".into();
        if out.warm_ups == Some(u8::MAX)
            || [out.clear_minutes, out.mil_minutes, out.distance_km].contains(&Some(u16::MAX))
        {
            out.notes.push(
                "A counter is at its reporting limit. The actual total may be higher.".into(),
            );
        }
        let Some([a, b, c, d]) = self.since else {
            out.notes
                .push("PID 01 unavailable. Monitor support and lamp status unknown.".into());
            return out;
        };
        out.mil = Some(a & 0x80 != 0);
        out.dtc_count = Some(a & 0x7f);
        let diesel = b & 8 != 0;
        out.family = if diesel { "Compression" } else { "Spark" }.into();
        let reserved = if diesel { 0x14 } else { 0x10 };
        let supported = (b & 7, c & !reserved);
        if b & 0x80 != 0 || (c | d) & reserved != 0 {
            out.notes
                .push("PID 01 has reserved bits set. Those bits are omitted.".into());
        }
        if (b >> 4) & 7 & !supported.0 != 0 || d & !c & !reserved != 0 {
            out.notes.push(
                "PID 01 marks an unadvertised test incomplete. Check the original response.".into(),
            );
        }
        let cycle = self.cycle.and_then(|[x, y, z, w]| {
            if x != 0 || (b ^ y) & 8 != 0 || y & 0x80 != 0 || (z | w) & reserved != 0 {
                out.notes.push(
                    "PID 41 withheld. Monitor family differs or reserved bits are set.".into(),
                );
                return None;
            }
            if (y | y >> 4) & 7 & !supported.0 != 0 || (z | w) & !supported.1 != 0 {
                out.notes
                    .push("PID 41 flags a test absent from PID 01. That test is omitted.".into());
            }
            Some((y, z, w))
        });
        let names = if diesel { DIESEL } else { SPARK };
        for (group, enabled, incomplete, current) in [
            (
                &COMMON[..],
                supported.0,
                b >> 4,
                cycle.map(|(y, _, _)| (y, y >> 4)),
            ),
            (&names[..], supported.1, d, cycle.map(|(_, z, w)| (z, w))),
        ] {
            for (i, name) in group.iter().enumerate() {
                let bit = 1u8 << i;
                if enabled & bit == 0 {
                    continue;
                }
                let state = |mask: u8| {
                    if mask & bit == 0 {
                        "complete"
                    } else {
                        "incomplete"
                    }
                };
                out.since_clear
                    .push(format!("{name} · {}", state(incomplete)));
                if let Some((active, pending)) = current {
                    let flag = if active & bit != 0 {
                        "enabled"
                    } else {
                        "disabled"
                    };
                    out.this_cycle
                        .push(format!("{name} · {flag} · {}", state(pending)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOG: &str = include_str!("../../tests/fixtures/readiness29.log");

    #[test]
    fn published_data_fields_are_kept_separate() {
        // J1979 May 2007 Tables 133 and 134, PID 01 fields only.
        // Bit 4 in C in the first example is reserved in B2.
        let mut a = Raw::default();
        a.record(1, &[0x83, 0x33, 0xff, 0x63]).unwrap();
        let a = a.describe(0x10);
        assert_eq!((a.mil, a.dtc_count), (Some(true), Some(3)));
        assert_eq!(a.since_clear.len(), 9);
        assert!(
            a.since_clear
                .contains(&"Oxygen sensor heater · incomplete".into())
        );
        assert!(a.since_clear.contains(&"Secondary air · complete".into()));
        assert!(a.notes.iter().any(|s| s.contains("reserved")));
        let mut b = Raw::default();
        b.record(1, &[1, 0x44, 0, 0]).unwrap();
        let b = b.describe(0x18);
        assert_eq!((b.mil, b.dtc_count), (Some(false), Some(1)));
        // Use the normative B2 bit polarity even when an example caption differs.
        assert_eq!(b.since_clear, ["Comprehensive components · incomplete"]);
    }

    #[test]
    fn different_layouts_and_cycle_enable_bits() {
        let a = crate::analyze(LOG.into());
        assert_eq!((a.damaged, a.skipped, a.readiness.len()), (0, 0, 2));
        let r = &a.readiness[0];
        assert_eq!(r.family, "Compression");
        assert_eq!(
            r.since_clear[3..],
            [
                "Boost pressure · complete",
                "Exhaust gas sensor · complete",
                "Particulate filter · incomplete"
            ]
        );
        assert_eq!(
            r.this_cycle[3..],
            [
                "Boost pressure · enabled · incomplete",
                "Exhaust gas sensor · enabled · complete",
                "Particulate filter · disabled · incomplete"
            ]
        );
        assert!(r.notes.is_empty());
        assert_eq!(
            a.readiness[1].since_clear,
            ["Comprehensive components · complete", "Catalyst · complete"]
        );
        assert!(a.readiness[1].this_cycle.is_empty());
        let changed = crate::analyze(LOG.replace("0F2848", "0F2808"));
        assert_eq!(
            changed.readiness[0].this_cycle[5],
            "Particulate filter · disabled · complete"
        );
        assert!(a.faults.is_empty());
    }

    #[test]
    fn unsupported_or_inconsistent_bits_do_not_acquire_names() {
        for bytes in ["010F2848", "00072848", "008F2848", "000F3848", "000F2858"] {
            let a = crate::analyze(LOG.replace("000F2848", bytes));
            let r = &a.readiness[0];
            assert!(r.this_cycle.is_empty() && !r.since_clear.is_empty());
            assert!(r.notes[0].contains("withheld"));
        }
        let a = crate::analyze(LOG.replace("820F6840", "820F0C40"));
        let r = &a.readiness[0];
        assert_eq!(r.since_clear.len(), 4);
        assert_eq!(r.notes.len(), 3);
        assert!(!r.this_cycle.iter().any(|s| s.contains("Particulate")));
        let mut missing = Raw::default();
        missing.record(0x41, &[0, 0x0f, 0x88, 0]).unwrap();
        let unknown = missing.describe(0x10);
        assert!(unknown.this_cycle.is_empty() && unknown.mil.is_none());
        assert_eq!(unknown.family, "Unknown");
    }

    #[test]
    fn zero_saturation_and_unavailable_are_distinct() {
        for value in [0, 255] {
            let mut r = Raw::default();
            r.record(0x30, &[value]).unwrap();
            for pid in [0x31, 0x4d, 0x4e] {
                r.record(pid, &[value, value]).unwrap();
            }
            let r = r.describe(0x10);
            assert_eq!(r.warm_ups, Some(value));
            for v in [r.distance_km, r.mil_minutes, r.clear_minutes] {
                assert_eq!(v, Some(u16::from(value) * 257));
            }
            assert_eq!(r.notes.len(), if value == 0 { 1 } else { 2 });
        }
    }

    #[test]
    fn no_results_for_unverified_reads() {
        for bad in [
            LOG.replace("readiness29", "obd29"),
            LOG.replace("false", "true"),
            LOG.replace("064141", "054141"),
            LOG.replacen("06412000018001", "06412000010001", 1),
            LOG.trim_end().into(),
            LOG.split_once('\n').unwrap().1.into(),
        ] {
            assert!(crate::analyze(bad).readiness.is_empty());
        }
        assert!(crate::inspect_log(LOG.into(), true).readiness.is_empty());
    }
}
