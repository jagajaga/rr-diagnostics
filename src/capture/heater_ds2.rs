//! Offline L322 heater evidence only. See docs/ahcm.md for assumptions.
//! No default node address, no request builder and no vehicle interaction.
use super::{Analysis, ds2};
use serde::Deserialize;

#[derive(Debug, uniffi::Record, serde::Serialize)]
pub struct HeaterFault {
    pub source: String,
    pub code: String,
    pub occurrences: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    event: String,
    version: u8,
    protocol: String,
    pin: u8,
    module: String,
    vin: String,
    origin: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    t: f64,
    dir: String,
    data: String,
}

// ds2::read_json has already paired requests with replies, checked lengths,
// address, XOR, timing within each pair, and at most one optional local echo.
// Here bind every request to its packet and require one coherent exchange.
fn parse(log: &str, a: &Analysis) -> Option<(usize, String, Vec<HeaterFault>)> {
    if log.len() > 65536
        || a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || a.sequence_gaps != 0
        || !(1..=257).contains(&a.packets.len())
    {
        return None;
    }
    let mut lines = log.lines();
    let h: Header = serde_json::from_str(lines.next()?).ok()?;
    if h.event != "session"
        || h.version != 1
        || h.protocol != "DS2"
        || h.pin != 8
        || !matches!(h.module.as_str(), "AHCM" | "FBH")
        || !matches!(h.origin.as_str(), "reference" | "synthetic")
        || h.vin.len() != 17
        || h.vin.bytes().any(|b| b.is_ascii_lowercase())
    {
        return None;
    }
    let profile = crate::identify(h.vin)?;
    if !(2007..=2009).contains(&profile.year) || profile.engine != "3.6 TDV8" {
        return None;
    }
    let node = *a.packets.first()?.bytes.first()?;
    if matches!(node, 0 | 0xf1 | 0xff) {
        return None;
    }
    let mut last = 0.;
    let mut requests = Vec::new();
    for line in lines {
        let row: Row = serde_json::from_str(line).ok()?;
        if !(last..1e11).contains(&row.t) {
            return None;
        }
        last = row.t;
        match row.dir.as_str() {
            "tx" => {
                let b = ds2::octets(&row.data)?;
                let packet = a.packets.get(requests.len())?;
                if !ds2::valid(&b)
                    || b[0] != node
                    || !ds2::valid(&packet.bytes)
                    || packet.bytes[0] != node
                    || packet.bytes[2] != 0xa0
                    || packet.time < row.t
                    || packet.time - row.t > 5.
                {
                    return None;
                }
                requests.push(b);
            }
            "rx" => {}
            _ => return None,
        }
    }
    if requests.len() != a.packets.len() {
        return None;
    }
    let mut start = 0;
    if matches!(requests.first()?.as_slice(), [_, 4, 0, _]) {
        let id = &a.packets[0].bytes;
        if id[3..id.len() - 1].iter().all(|v| matches!(v, 0 | 255)) {
            return None;
        }
        start = 1;
    }
    let count_reply = &a.packets.get(start)?.bytes;
    if count_reply.len() != 5 {
        return None;
    }
    let count = count_reply[3];
    if requests.len() != start + 1 + usize::from(count) {
        return None;
    }
    let mut faults = vec![];
    for (index, tx) in requests[start..].iter().enumerate() {
        if !matches!(tx.as_slice(), [_, 5, 4, n, _] if usize::from(*n) == index) {
            return None;
        }
        if index != 0 {
            let packet = &a.packets[start + index];
            let b = &packet.bytes;
            if b.len() != 8 || b[3] != count {
                return None;
            }
            faults.push(HeaterFault {
                source: packet.source.clone(),
                code: format!("0x{:02X}{:02X}", b[4], b[5]),
                occurrences: b[6],
            });
        }
    }
    Some((start, h.origin, faults))
}

pub(super) fn annotate(log: &str, a: &mut Analysis) {
    let Some((start, origin, faults)) = parse(log, a) else {
        return;
    };
    let label = format!(
        "AHCM candidate · {} records · {origin} · {} · file label only · module and layout unverified",
        faults.len(),
        a.packets[start].source
    );
    a.events.push(label.clone());
    a.packets[start].description = Some(label);
    for (packet, fault) in a.packets[start + 1..].iter_mut().zip(&faults) {
        let note = format!(
            "AHCM candidate · {origin} · {} · {} · possible occurrence byte {} · current status unknown",
            fault.source, fault.code, fault.occurrences
        );
        a.events.push(note.clone());
        packet.description = Some(note);
    }
    a.heater_faults = faults;
}

#[cfg(test)]
mod tests {
    use crate::analyze;

    const TRACE: &str = include_str!("../../tests/fixtures/ahcm.jsonl");

    #[test]
    fn labelled_complete_recording_preserves_candidates_only() {
        for log in [TRACE.to_owned(), TRACE.replace("AHCM", "FBH")] {
            let a = analyze(log);
            assert!(a.vins.is_empty() && a.faults.is_empty() && a.uds_sources.is_empty());
            assert!(
                a.events
                    .iter()
                    .any(|e| e.starts_with("AHCM candidate · 2 records · synthetic"))
            );
            assert_eq!(a.packets.len(), 3);
            assert_eq!(a.heater_faults.len(), 2);
            let f = &a.heater_faults;
            assert_eq!(f[0].source, "DS2 ED");
            assert_eq!((f[0].code.as_str(), f[0].occurrences), ("0x0608", 1));
            assert_eq!((f[1].code.as_str(), f[1].occurrences), ("0x0B04", 0));
            assert!(
                a.events
                    .iter()
                    .any(|e| e.starts_with("AHCM candidate · 2 records"))
            );
        }
        let labelled = analyze(TRACE.replace("synthetic", "reference"));
        assert!(
            labelled
                .events
                .iter()
                .any(|e| e.starts_with("AHCM candidate · 2 records · reference"))
        );
        // Uncatalogued codes retain the high bit; never assume a status flag.
        let a = analyze(TRACE.replace("ED08A00206080148", "ED08A002800401C2"));
        assert_eq!(a.heater_faults[0].code, "0x8004");
    }

    #[test]
    fn zero_requires_an_explicit_valid_count() {
        let prefix = TRACE.lines().take(5).collect::<Vec<_>>().join("\n");
        let zero = prefix.replace("A0024A", "A00048");
        let a = analyze(zero.clone());
        assert!(a.heater_faults.is_empty());
        assert!(
            a.events
                .iter()
                .any(|e| e.starts_with("AHCM candidate · 0 records"))
        );
        let with_id = zero.replacen(
            r#"{"t":0.0,"dir":"tx""#,
            concat!(
                "{\"t\":0.0,\"dir\":\"tx\",\"data\":\"ED0400E9\"}\n",
                "{\"t\":0.0,\"dir\":\"rx\",\"data\":\"ED06A0010248\"}\n",
                "{\"t\":0.0,\"dir\":\"tx\""
            ),
            1,
        );
        let a = analyze(with_id);
        assert_eq!(a.packets.len(), 2);
        assert!(
            a.events
                .iter()
                .any(|e| e.starts_with("AHCM candidate · 0 records"))
        );
        assert!(
            analyze(prefix)
                .events
                .iter()
                .all(|e| !e.starts_with("AHCM candidate"))
        );
    }

    #[test]
    fn no_partial_annotations_or_guessing() {
        for (old, new) in [
            ("AHCM", "PAM"),
            ("synthetic", "recording"),
            ("DS2", "CAN"),
            (r#""pin":8"#, r#""pin":7"#),
            ("SALLMAM738", "SALLMAM338"),
            ("SALLMAM738", "SALLMAM73A"),
            ("SALLMAM738", "SALLMAM73I"),
            (r#""t":1.0,"#, r#""t":0.0,"#),
            (r#""t":2.05,"#, r#""t":7.01,"#),
            (r#""t":2.05,"#, r#""t":2.05,"other":0,"#),
            ("ED050401ED", "ED050402EE"),
            ("ED050402EE", "ED050403EF"),
            ("A0024A", "A0034B"),
            ("A0024A", "A00048"),
            ("ED08A00206080148", "ED08A0010608014B"),
            ("ED08A00206080148", "ED08A00206080149"),
            ("ED08A00206080148", "ED07A002060846"),
            ("ED08A00206080148", "ED09A0020608010049"),
            ("ED08A00206080148", "ED089F0206080177"),
            ("ED08A00206080148", "ED050401EDED050401EDED08A00206080148"),
            ("ED08A0020B040048", "EC08A0020B040049"),
        ] {
            let log = TRACE.replace(old, new);
            assert_ne!(log, TRACE);
            let a = analyze(log);
            assert!(a.heater_faults.is_empty(), "{new}");
            assert!(
                a.events.iter().all(|e| !e.starts_with("AHCM candidate")),
                "{new}"
            );
        }
    }
}
