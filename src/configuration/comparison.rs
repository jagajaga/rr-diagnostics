//! Two approved XML summaries. File order is chosen by the operator.
//! A changed export is evidence to review, never a programming instruction.
use super::{
    ConfigurationReport, ConfigurationSetting, ConfigurationSource, Result, Snapshot, snapshot,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, uniffi::Record)]
pub struct ConfigurationComparison {
    pub error: String,
    pub vehicle: String,
    pub year: u16,
    pub active: String,
    pub source_type: String,
    pub session_relation: String,
    pub readback_note: String,
    pub warnings: Vec<String>,
    pub unchanged: u32,
    pub changes: Vec<ConfigurationChange>,
}

#[derive(Debug, Serialize, uniffi::Record)]
pub struct ConfigurationChange {
    pub key: String,
    pub title: String,
    pub scope: String,
    pub status: String,
    pub before: String,
    pub after: String,
    pub detail: String,
}

#[uniffi::export]
pub fn compare_configurations(
    first_path: String,
    first_digest: String,
    second_path: String,
    second_digest: String,
) -> ConfigurationComparison {
    let run = || {
        let first = approved(&first_path, &first_digest)?;
        let second = approved(&second_path, &second_digest)?;
        compare(&first, &second)
    };
    run().unwrap_or_else(|error| ConfigurationComparison {
        error: error.into(),
        ..Default::default()
    })
}

fn approved(path: &str, digest: &str) -> Result<Snapshot> {
    let file = snapshot(path)?;
    if file.report.fingerprint != digest {
        return Err("A configuration file changed. Open and review both summaries again.");
    }
    Ok(file)
}

fn active_source(report: &ConfigurationReport) -> Result<&ConfigurationSource> {
    report
        .sources
        .iter()
        .find(|s| s.name == report.active && s.validity == "1" && s.upload == "1")
        .ok_or("Both summaries need a valid, available active source. Review their source details.")
}

fn entries(report: &ConfigurationReport) -> BTreeMap<&str, &ConfigurationSetting> {
    report
        .settings
        .iter()
        .map(|s| (s.key.as_str(), s))
        .collect()
}

fn evidence(item: &ConfigurationSetting) -> BTreeMap<&str, Option<&str>> {
    item.differences
        .iter()
        .map(|d| (d.source.as_str(), Some(d.value.as_str())))
        .chain(item.unavailable.iter().map(|s| (s.as_str(), None)))
        .collect()
}

fn source_delta(a: &ConfigurationSetting, b: &ConfigurationSetting) -> String {
    let old = evidence(a);
    let new = evidence(b);
    let names = old
        .keys()
        .chain(new.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    let changed = names
        .into_iter()
        .filter(|name| old.get(name) != new.get(name))
        .collect::<Vec<_>>();
    if changed.is_empty() {
        return String::new();
    }
    let state = |entry: Option<&Option<&str>>| match entry {
        Some(Some(_)) => "mismatch",
        Some(None) => "unavailable",
        None => "no entry",
    };
    let mut detail = String::new();
    for name in changed {
        let before = state(old.get(name));
        let after = state(new.get(name));
        if before == after {
            detail.push_str(&format!(" {name} reported a different mismatch value."));
        } else {
            detail.push_str(&format!(" {name} · {before} → {after}."));
        }
    }
    detail.push_str(" A missing entry cannot confirm agreement.");
    detail
}

fn compare(first: &Snapshot, second: &Snapshot) -> Result<ConfigurationComparison> {
    if first.vin.is_none() || first.vin != second.vin {
        return Err("Both summaries must contain the same complete, recognized L322 VIN.");
    }
    let a = &first.report;
    let b = &second.report;
    let left_source = active_source(a)?;
    let right_source = active_source(b)?;
    if a.active != b.active || left_source.role != right_source.role {
        return Err(
            "Active source or role differs. Use two summaries from the same source and role.",
        );
    }
    if left_source.source_type != right_source.source_type || left_source.source_type == "unknown" {
        return Err(
            "Both active sources must have the same known type. Check whether each SDD source is a module or a file.",
        );
    }
    let (relation, note) = match (&first.session, &second.session) {
        (Some(x), Some(y)) if x == y => (
            "same",
            "Same session label. SDD may be reusing saved readings. Start a new session to check the vehicle.",
        ),
        (Some(_), Some(_)) => (
            "different",
            "Different session labels. Confirm that each session read the vehicle independently.",
        ),
        _ => (
            "unknown",
            "Session labels missing or incomplete. Confirm that the second summary came from a fresh vehicle read.",
        ),
    };
    let mut out = ConfigurationComparison {
        source_type: left_source.source_type.clone(),
        session_relation: relation.into(),
        readback_note: if left_source.source_type == "file" {
            "Both active sources are files. This comparison cannot verify current ECU settings."
                .into()
        } else {
            note.into()
        },
        vehicle: a.vehicle.clone(),
        year: a.year,
        active: a.active.clone(),
        ..Default::default()
    };
    if left_source.role.is_empty() {
        out.warnings
            .push("Neither file identifies the active source role.".into());
    }
    for (prefix, report) in [("First", a), ("Second", b)] {
        for warning in &report.warnings {
            out.warnings.push(format!("{prefix} · {warning}"));
        }
    }
    let sources = |r: &ConfigurationReport| {
        r.sources
            .iter()
            .map(|s| {
                (
                    s.name.clone(),
                    (
                        s.role.clone(),
                        s.source_type.clone(),
                        s.validity.clone(),
                        s.upload.clone(),
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    if sources(a) != sources(b) {
        out.warnings.push("The source list, types, roles or status codes differ. Check the original files before interpreting mismatches.".into());
    }
    if a.fingerprint == b.fingerprint && !a.fingerprint.is_empty() {
        out.warnings.push(
            "The files are byte-for-byte identical. This cannot verify an independent readback."
                .into(),
        );
    }
    let left = entries(a);
    let right = entries(b);
    let keys = left
        .keys()
        .chain(right.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    for key in keys {
        let old = left.get(key).copied();
        let new = right.get(key).copied();
        let item = new.or(old).unwrap();
        let mut extra = String::new();
        let (status, detail) = match (old, new) {
            (None, Some(_)) => ("added", "Only the second file lists this setting."),
            (Some(_), None) => ("removed", "Only the first file lists this setting."),
            (Some(x), Some(y)) => {
                extra = source_delta(x, y);
                let from = &first.values[key];
                let to = &second.values[key];
                if x.scope != y.scope {
                    extra = format!(
                        " First scope [{}], second scope [{}].{}",
                        x.scope, y.scope, extra
                    );
                    (
                        "scope_changed",
                        "Different setting scopes. Values cannot be compared.",
                    )
                } else if x.value.is_empty() || y.value.is_empty() {
                    (
                        "unavailable",
                        "An active value is missing. Change is unknown.",
                    )
                } else if from.kind != to.kind || from.raw.is_empty() != to.raw.is_empty() {
                    (
                        "unavailable",
                        "Data type or raw value coverage differs. Change is unknown.",
                    )
                } else if from.raw != to.raw {
                    ("changed", "Reported raw values differ.")
                } else if from != to && !from.raw.is_empty() {
                    (
                        "display_changed",
                        "The displayed value differs but the raw value matches.",
                    )
                } else if from != to && x.value != y.value {
                    ("changed", "Text differs. Raw values are unavailable.")
                } else if from != to {
                    (
                        "unavailable",
                        "The files encode the same display text differently.",
                    )
                } else if !extra.is_empty() {
                    ("sources_changed", "Active value matches.")
                } else {
                    out.unchanged += 1;
                    continue;
                }
            }
            _ => unreachable!(),
        };
        out.changes.push(ConfigurationChange {
            key: key.into(),
            title: item.title.clone(),
            scope: item.scope.clone(),
            status: status.into(),
            before: old.map(|s| s.value.clone()).unwrap_or_default(),
            after: new.map(|s| s.value.clone()).unwrap_or_default(),
            detail: format!("{detail}{extra}"),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuration::{parse_snapshot, read_configuration};
    const FILE: &str = "tests/fixtures/ccf.xml";
    const AFTER: &str = "tests/fixtures/ccf-after.xml";
    const XML: &str = include_str!("../../tests/fixtures/ccf.xml");

    fn changed(from: &str, to: &str) -> Result<ConfigurationComparison> {
        let xml = XML.replacen(from, to, 1);
        assert_ne!(xml, XML);
        compare(&parse_snapshot(XML)?, &parse_snapshot(&xml)?)
    }

    #[test]
    fn vehicle_and_active_source_must_match() {
        for (old, new) in [
            ("123456", "123455"),
            ("SALLMAM738A123456", ""),
            ("SALLMAM738A123456", "SALLMAM738A12345I"),
            (
                "</full_vin>",
                "</full_vin><full_vin>SALLMAM738A123456</full_vin>",
            ),
            ("role=\"master\"", "role=\"backup\""),
            ("validity=\"1\"", "validity=\"2\""),
            ("upload=\"1\"", "upload=\"0\""),
        ] {
            assert!(changed(old, new).is_err(), "{old}");
        }
        let nested = parse_snapshot(&XML.replace("vehiclemodel", "vehiclevariant")).unwrap();
        assert_eq!(
            compare(&parse_snapshot(XML).unwrap(), &nested)
                .unwrap()
                .unchanged,
            3
        );
        let other = parse_snapshot(&XML.replace("IPC_SYSTEM", "OTHER_SYSTEM")).unwrap();
        assert!(compare(&parse_snapshot(XML).unwrap(), &other).is_err());
        let missing = parse_snapshot(&XML.replace("SALLMAM738A123456", "")).unwrap();
        assert!(compare(&missing, &missing).is_err());
    }

    #[test]
    fn configuration_source_types_and_sessions_stay_distinct() {
        for kind in ["file", "other", "", "Module", " module "] {
            assert!(changed("type=\"module\"", &format!("type=\"{kind}\"")).is_err());
        }
        let source =
            |kind: &str| parse_snapshot(&XML.replacen("type=\"module\"", kind, 1)).unwrap();
        let file = source("type=\"file\"");
        let missing = source("");
        assert_eq!(missing.report.sources[0].source_type, "unknown");
        assert!(compare(&missing, &missing).is_err());
        let files = compare(&file, &file).unwrap();
        assert_eq!(files.source_type, "file");
        assert!(files.readback_note.contains("files"));
        let backup = changed(
            "role=\"backup\" type=\"module\"",
            "role=\"backup\" type=\"file\"",
        )
        .unwrap();
        assert!(backup.warnings.iter().any(|w| w.contains("types")));
        let tagged = |tag: &str| {
            parse_snapshot(&XML.replace(
                "<ccf_summary>",
                &format!("<ccf_summary><system><session>{tag}</session></system>"),
            ))
            .unwrap()
        };
        let first = tagged("private-session-A");
        for (next, expected) in [
            ("private-session-A", "same"),
            ("private-session-B", "different"),
            ("", "unknown"),
        ] {
            let comparison = compare(&first, &tagged(next)).unwrap();
            assert_eq!(comparison.session_relation, expected);
            assert!(
                !serde_json::to_string(&comparison)
                    .unwrap()
                    .contains("private-session")
            );
        }
        assert!(
            !serde_json::to_string(&first.report)
                .unwrap()
                .contains("private-session")
        );
        assert!(
            changed(
                "<ccf_summary>",
                "<ccf_summary><system><session/><session/></system>"
            )
            .is_err()
        );
    }

    #[test]
    fn distinguish_display_raw_missing_and_source_evidence() {
        for (old, new, status) in [
            ("formatted=\"4\"", "formatted=\"6\"", "display_changed"),
            (">04</data>", ">06</data>", "changed"),
            (">04</data>", "></data>", "unavailable"),
            ("type=\"BIN\"", "type=\"ASCII\"", "unavailable"),
            ("<tm>Studio</tm>", "<tm/>", "unavailable"),
            ("personalisation", "other", "scope_changed"),
            ("Concert", "Lecture", "sources_changed"),
            ("Studio", "Lecture", "changed"),
        ] {
            let comparison = changed(old, new).unwrap();
            assert_eq!(comparison.unchanged, 2);
            assert_eq!(comparison.changes.len(), 1);
            assert_eq!(comparison.changes[0].status, status, "{old}");
        }
        let missing = XML.replace("<tm>Studio</tm>", "<tm/>");
        let s = parse_snapshot(&missing).unwrap();
        let same = compare(&s, &s).unwrap();
        assert_eq!(same.changes[0].status, "unavailable");
        assert_eq!(same.unchanged, 2);
    }

    #[test]
    fn compare_by_key_in_both_directions() {
        let added = changed("TEST_REGION", "ANOTHER").unwrap();
        assert_eq!(added.unchanged, 2);
        assert_eq!(added.changes[0].status, "added");
        assert_eq!(added.changes[1].status, "removed");
        let first = read_configuration(FILE.into()).fingerprint;
        let second = read_configuration(AFTER.into()).fingerprint;
        let c = compare_configurations(FILE.into(), first.clone(), AFTER.into(), second.clone());
        assert_eq!(c.error, "");
        assert_eq!(c.unchanged, 1);
        assert_eq!(c.changes.len(), 2);
        assert!(c.changes[0].detail.contains("PCM_SYSTEM"));
        assert_eq!(c.changes[1].after, "BIN 6 · raw 06");
        let output = serde_json::to_string(&c).unwrap();
        for secret in ["123456", FILE, AFTER, &first, &second] {
            assert!(!output.contains(secret));
        }
        let reverse =
            compare_configurations(AFTER.into(), second.clone(), FILE.into(), first.clone());
        assert_eq!(reverse.changes[1].after, c.changes[1].before);
        for (a, b) in [(&first, &first), (&second, &second)] {
            let failed = compare_configurations(FILE.into(), a.clone(), AFTER.into(), b.clone());
            assert!(
                !failed.error.is_empty() && failed.vehicle.is_empty() && failed.changes.is_empty()
            );
        }
        let same = compare_configurations(FILE.into(), first.clone(), FILE.into(), first);
        assert!(same.changes.is_empty() && same.unchanged == 3);
        assert!(same.warnings.iter().any(|w| w.contains("identical")));
    }
}
