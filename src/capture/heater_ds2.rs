//! L322 heater evidence and the stricter reference gate for the isolated bench.
//! See docs/ahcm.md. No assumed address or general-purpose request replay.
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
fn parse(log: &str, a: &Analysis, bench: bool) -> Option<(usize, Header, Vec<HeaterFault>)> {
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
        || !matches!(h.origin.as_str(), "reference" | "synthetic" | "recording")
        || h.vin.len() != 17
        || h.vin.bytes().any(|b| b.is_ascii_lowercase())
    {
        return None;
    }
    let profile = crate::identify(h.vin.clone())?;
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
        let previous = last;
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
                    || (bench
                        && (packet.time == row.t || (!requests.is_empty() && row.t == previous)))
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
    Some((start, h, faults))
}

const MAX_RECORDS: u8 = 8;

pub(crate) struct Reference {
    pub node: u8,
    pub identity: Vec<u8>,
    pub vin: String,
    pub max_records: u8,
}

impl Reference {
    pub fn load(log: &str, year: u16, engine: &str) -> Result<Self, String> {
        let missing = "Use an independent, complete pin 8 heater reference with identification.";
        if log.len() > 65536 {
            return Err(missing.into());
        }
        let a = ds2::read_json(log);
        let (start, header, faults) = parse(log, &a, true).ok_or(missing)?;
        if header.origin != "reference" || start != 1 {
            return Err(missing.into());
        }
        let profile = crate::identify(header.vin.clone()).ok_or(missing)?;
        if profile.year != year || profile.engine != engine {
            return Err("Select the heater reference’s model year and engine.".into());
        }
        if faults.len() > usize::from(MAX_RECORDS) {
            return Err("Heater reference exceeds the eight-record bench limit.".into());
        }
        let identity = &a.packets[0].bytes;
        // A one-byte answer could be the count itself. Never qualify an
        // identity that is indistinguishable from a later answer in the file.
        if identity.len() < 6 || a.packets[1..].iter().any(|p| &p.bytes == identity) {
            return Err("Ambiguous heater identification reply.".into());
        }
        Ok(Self {
            node: identity[0],
            identity: identity.clone(),
            vin: header.vin,
            max_records: faults.len() as u8,
        })
    }

    // The parser verified ID, count and every consecutive record through
    // max_records. Only reconstruct those exact read forms. The recorded
    // request buffers never leave parse().
    pub fn request(&self, step: u8) -> Vec<u8> {
        if self.max_records > MAX_RECORDS || step > self.max_records + 1 {
            return Vec::new();
        }
        let node = self.node;
        if step == 0 {
            vec![node, 4, 0, node ^ 4]
        } else {
            let index = step - 1;
            vec![node, 5, 4, index, node ^ 5 ^ 4 ^ index]
        }
    }

    pub fn review(&self) -> String {
        if self.max_records > MAX_RECORDS {
            return "Invalid heater reference. No reads permitted.".into();
        }
        let reads = (0..=self.max_records + 1)
            .map(|step| crate::gateway::hex(&self.request(step)))
            .collect::<Vec<_>>()
            .join("  ");
        format!(
            "VIN {} (file label) · DS2 {:02X} · heater identification, count and up to {} records\nExpected ID reply {}\nPermitted reads {}",
            self.vin,
            self.node,
            self.max_records,
            crate::gateway::hex(&self.identity),
            reads
        )
    }
}

pub(super) fn recorded(log: &str, a: &Analysis, expected: Option<&Reference>) -> bool {
    let Some((1, h, faults)) = parse(log, a, true) else {
        return false;
    };
    // The driver labels even an FBH reference as AHCM when recording.
    let id = &a.packets[0].bytes;
    h.origin == "recording"
        && h.module == "AHCM"
        && id.len() >= 6
        && faults.len() <= usize::from(MAX_RECORDS)
        && a.packets.iter().enumerate().skip(1).all(|(i, packet)| {
            !a.packets[..i]
                .iter()
                .any(|other| other.bytes == packet.bytes)
        })
        && expected.is_none_or(|r| {
            r.vin == h.vin
                && r.node == id[0]
                && &r.identity == id
                && faults.len() <= usize::from(r.max_records)
        })
}

pub(super) fn annotate(log: &str, a: &mut Analysis) {
    let Some((start, Header { origin, .. }, faults)) = parse(log, a, false) else {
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

    // Synthetic conversations for guard tests only. Never open a transport.
    fn bench_trace(count: u8) -> String {
        let header = TRACE
            .lines()
            .next()
            .unwrap()
            .replace("synthetic", "reference");
        let mut lines = vec![header];
        let mut frame = |dir: &str, payload: &[u8]| {
            let mut bytes = vec![0xed, (payload.len() + 3) as u8];
            bytes.extend_from_slice(payload);
            bytes.push(bytes.iter().fold(0u8, |xor, b| xor ^ b));
            let t = lines.len();
            lines.push(
                serde_json::json!({"t":t,"dir":dir,"data":crate::gateway::hex(&bytes)}).to_string(),
            );
        };
        frame("tx", &[0]);
        frame("rx", &[0xa0, 1, 2]);
        frame("tx", &[4, 0]);
        frame("rx", &[0xa0, count]);
        for i in 1..=count {
            frame("tx", &[4, i]);
            frame("rx", &[0xa0, count, 6, 8, i]);
        }
        lines.join("\n")
    }

    #[test]
    fn bench_reference_bounds_reads_to_evidence() {
        for count in [0, 2, 8] {
            let log = bench_trace(count);
            let r = super::Reference::load(&log, 2008, "3.6 TDV8").unwrap();
            assert_eq!(r.node, 0xed);
            assert_eq!(r.max_records, count);
            assert_eq!(r.vin, "SALLMAM738A123456");
            assert_eq!(crate::gateway::hex(&r.identity), "ED06A0010248");
            let review = r.review();
            assert!(review.contains(&r.vin) && review.contains("ED06A0010248"));
            let tx = log.lines().skip(1).step_by(2);
            for (step, row) in tx.enumerate() {
                let row: super::Row = serde_json::from_str(row).unwrap();
                assert_eq!(crate::gateway::hex(&r.request(step as u8)), row.data);
                assert!(review.contains(&row.data));
            }
            assert!(r.request(count + 2).is_empty() && r.request(255).is_empty());
        }
    }

    #[test]
    fn refuse_ambiguous_mismatched_and_reused_references() {
        let log = bench_trace(2);
        let load = |s: &str| super::Reference::load(s, 2008, "3.6 TDV8");
        assert!(load(&log.replace("AHCM", "FBH")).is_ok());
        assert!(load(&TRACE.replace("synthetic", "reference")).is_err());
        assert!(load(&bench_trace(9)).is_err());
        assert!(super::Reference::load(&log, 2007, "3.6 TDV8").is_err());
        assert!(super::Reference::load(&log, 2008, "4.2 V8 SC").is_err());
        for origin in ["recording", "synthetic"] {
            let offline = log.replace("reference", origin);
            assert!(load(&offline).is_err());
            assert_eq!(analyze(offline).heater_faults.len(), 2);
        }
        for (old, new) in [
            ("reference", "incomplete"),
            ("AHCM", "PAM"),
            (r#""pin":8"#, r#""pin":7"#),
            ("SALLMAM738", "SALLMAM739"),
            ("SALLMAM738", "SALLMAM338"),
            ("SALLMAM738", "SALLMAM73I"),
            ("ED0400E9", "ED0401E8"),
            ("ED06A0010248", "ED06A0010249"),
            ("ED06A0010248", "ED06A000004B"),
            ("ED06A0010248", "ED05A0024A"),
            ("ED06A0010248", "ED08A00206080148"),
            ("ED050400EC", "ED050401ED"),
            ("ED050402EE", "ED050401ED"),
            (r#""t":2"#, r#""t":1"#),
            (r#""t":3"#, r#""t":2"#),
            (r#""t":8"#, r#""t":13"#),
        ] {
            let bad = log.replace(old, new);
            assert_ne!(bad, log, "{old}");
            assert!(load(&bad).is_err(), "{new}");
        }
    }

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
            ("synthetic", "incomplete"),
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
