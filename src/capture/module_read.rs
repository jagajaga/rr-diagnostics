//! A fresh, single-source read has a narrower shape than a shared session.
//! Validate the payload independently at both ends of the local connection.
use super::{Analysis, SCAN_HEADER, ScanOutcome, analyze, parse};
use crate::wire::PART_IDS;

pub(crate) const LIMIT: usize = 2 * 1024 * 1024;

pub(crate) fn checked(action: &str, log: String) -> Option<Analysis> {
    if !matches!(action, "parts" | "archive") || log.len() > LIMIT {
        return None;
    }
    let outcome = ScanOutcome {
        operation: action.into(),
        ..Default::default()
    };
    let mut lines = log.lines();
    if lines.next()?.strip_prefix(SCAN_HEADER)? != serde_json::to_string(&outcome).ok()? {
        return None;
    }
    let (_, source, _) = parse(lines.clone().next()?)?;
    for line in lines {
        let (_, address, bytes) = parse(line)?;
        if address != source || !matches!(bytes[0] >> 4, 0..=2) {
            return None;
        }
    }
    let data = analyze(log);
    if !crate::wire::valid_module_source(&data, &source) {
        return None;
    }
    let ok = match action {
        "parts" => parts(&data),
        "archive" => {
            matches!(data.snapshot_coverage.as_slice(), [c] if c.source == source && c.verified)
        }
        _ => false,
    };
    ok.then_some(data)
}

fn parts(a: &Analysis) -> bool {
    let mut replies = a.packets.iter().map(|p| p.bytes.as_slice()).peekable();
    for id in std::iter::once(0xf190).chain(PART_IDS) {
        while replies.next_if(|p| *p == [0x7f, 0x22, 0x78]).is_some() {}
        match replies.next() {
            Some([0x7f, 0x22, 0x31]) if id != 0xf190 => (),
            Some([0x62, hi, lo, data @ ..])
                if u16::from_be_bytes([*hi, *lo]) == id && (1..=64).contains(&data.len()) =>
            {
                ()
            }
            _ => return false,
        }
    }
    replies.next().is_none()
}

#[uniffi::export]
pub fn matches_module_read(log: String, action: String, source: String, vin: String) -> bool {
    checked(&action, log)
        .is_some_and(|a| a.vins == [vin] && a.packets.first().is_some_and(|p| p.source == source))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tag(body: &str, action: &str) -> String {
        crate::annotate_scan(
            body.into(),
            "10 received frames".into(),
            action.into(),
            2008,
        )
    }

    #[test]
    fn exact_parts_sequence_and_source_required() {
        let prefix: String = include_str!("../../tests/fixtures/parts.log")
            .lines()
            .take(3)
            .map(|s| format!("{s}\n"))
            .collect();
        let mut body = prefix;
        for (i, id) in PART_IDS.iter().enumerate() {
            let frame = if i == 1 {
                "037F2231".into()
            } else {
                format!("0762{id:04X}54455331")
            };
            body.push_str(&format!("(1.{i}) hs0 18DAF110#{frame}\n"));
        }
        let log = tag(&body, "parts");
        let matches = |source: &str, vin: &str| {
            matches_module_read(log.clone(), "parts".into(), source.into(), vin.into())
        };
        assert!(matches("hs0 18DAF110", "SALLMAM738A123456"));
        assert!(!matches("hs0 18DAF118", "SALLMAM738A123456"));
        assert!(!matches("hs0 18DAF110", "SALLMAM738A123457"));
        for changed in [
            log.replace("62F111", "62F112"),
            log.replace("7F2231", "7F2211"),
            log.replacen("18DAF110", "18DAF118", 1),
            log.replace("cleanup_uncertain\":false", "cleanup_uncertain\":true"),
            log.replace("incomplete\":false", "incomplete\":true"),
            log.replace("parts", "archive"),
            body,
            format!("{log}(3.0) hs0 18DAF110#037F2278\n"),
            format!("{log}(4.0) hs0 18DAF110#300000\n"),
            format!("{log}# more\n"),
            tag(include_str!("../../tests/fixtures/parts.log"), "parts"),
        ] {
            assert!(checked("parts", changed).is_none());
        }
    }

    #[test]
    fn archive_requires_two_matching_rechecks() {
        let body = include_str!("../../tests/fixtures/archive.log");
        let log = tag(body, "archive");
        assert!(checked("archive", log.clone()).is_some());
        assert!(checked("parts", log.clone()).is_none());
        assert!(checked("archive", log.replacen("5902AF", "5902AE", 1)).is_none());
        assert!(checked("archive", log.replacen("5903", "5902", 1)).is_none());
        assert!(
            checked(
                "archive",
                tag(&body.replace("18DAF110", "18DAF1FF"), "archive")
            )
            .is_none()
        );
    }
}
