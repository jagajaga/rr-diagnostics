// Only the response parser populates CAN UDS sources. It excludes serial
// diagnostics, including K-line captures containing a 59 02 payload.
use rrdiagnostics::{Analysis, Fault};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MAX_CODES: usize = 12;
const MAX_SOURCES: usize = 8;

struct Evidence<'a> {
    first: &'a Fault,
    last: &'a Fault,
    count: usize,
}

fn sample(fault: &Fault) -> Value {
    json!({"time":fault.time,"status":fault.status,"availability":fault.availability})
}

pub(super) fn shared_faults(a: &Analysis) -> Option<Value> {
    let labels: BTreeMap<_, _> = a
        .uds_sources
        .iter()
        .filter(|s| s.fault_reply_count > 0)
        .map(|s| (s.source.as_str(), s.module_candidate.as_deref()))
        .collect();
    if labels.len() < 2 {
        return None;
    }
    let mut groups = BTreeMap::<&str, BTreeMap<&str, Evidence>>::new();
    for fault in &a.faults {
        if fault.service != 0x59
            || !fault.code.starts_with('U')
            || !labels.contains_key(fault.source.as_str())
        {
            continue;
        }
        // The decoder includes the failure type in the code and preserves
        // the interface and identifier width in the response source.
        let row = groups
            .entry(&fault.code)
            .or_default()
            .entry(&fault.source)
            .or_insert(Evidence {
                first: fault,
                last: fault,
                count: 0,
            });
        row.count += 1;
        row.last = fault;
    }
    let mut shared: Vec<_> = groups.into_iter().filter(|(_, s)| s.len() > 1).collect();
    if shared.is_empty() {
        return None;
    }
    shared.sort_unstable_by_key(|(code, sources)| (std::cmp::Reverse(sources.len()), *code));
    let mut omitted = shared.len() > MAX_CODES;
    let mut codes = Vec::new();
    for (code, sources) in shared.iter().take(MAX_CODES) {
        omitted |= sources.len() > MAX_SOURCES;
        let mut rows = Vec::new();
        for (&source, row) in sources.iter().take(MAX_SOURCES) {
            omitted |= row.count > 2;
            let mut samples = vec![sample(row.first)];
            if row.count > 1 {
                samples.push(sample(row.last));
            }
            rows.push(json!({
                "source":source, "module_candidate":labels[source],
                "record_count":row.count, "records":samples
            }));
        }
        codes.push(json!({"code":code, "source_count":sources.len(), "sources":rows}));
    }
    Some(json!({
        "code_count":shared.len(), "codes":codes, "omitted":omitted,
        "incomplete_or_damaged":a.truncated || a.skipped!=0 || a.damaged!=0 || a.sequence_gaps!=0 ||
            a.scan_outcome.as_ref().is_some_and(|s| s.incomplete || s.cleanup_uncertain),
        "limits":"Same full U code in CAN 59 02 replies. Up to 12 codes by source count, 8 sources each, first and last records in capture order. Time is receipt in seconds. Status and availability are raw bytes. Use module_evidence for all records in a selected capture. Addresses and labels cannot prove separate ECUs, a common vehicle, simultaneous faults, affected bus or root cause."
    }))
}

#[cfg(test)]
mod tests {

    #[test]
    fn exact_suffix_and_multiple_sources_required() {
        let log = "(1) hs0 7E8#075902AFC1400008\n\
                   (2) hs0 7E8#075902FFC1400009\n\
                   (3) hs0 7E9#075902AFC1400108\n\
                   (4) hs0 7E8#075902AF132B2209\n\
                   (5) hs0 7E9#075902AF132B2209\n";
        assert!(super::shared_faults(&rrdiagnostics::analyze(log.into())).is_none());
        let a = rrdiagnostics::analyze(format!("{log}(6) hs0 7E9#075902AFC1400001"));
        let result = super::shared_faults(&a).unwrap();
        assert_eq!(result["code_count"], 1);
        let code = &result["codes"][0];
        assert_eq!(code["code"], "U0140-00");
        assert_eq!(code["source_count"], 2);
        let first = &code["sources"][0];
        assert_eq!(first["source"], "hs0 7E8");
        assert!(first["module_candidate"].is_null());
        assert_eq!(first["record_count"], 2);
        assert_eq!(
            first["records"],
            serde_json::json!([
                {"time":1.0,"status":8,"availability":175},
                {"time":2.0,"status":9,"availability":255}
            ])
        );
        assert_eq!(result["omitted"], false);
    }

    #[test]
    fn preserves_interface_width_and_source_specific_candidates() {
        let log = format!(
            "{}(1) hs0 18DAF110#075902AFC1400008\n\
             (2) ms0 18DAF180#075902FFC1400009\n\
             (3) ms0 18DAF110#075902FFC1400001\n\
             (4) ms0 701#075902FFC1400001\n\
             (5) ms0 00000701#075902FFC1400001",
            include_str!("../../../tests/survey.log")
        );
        let a = rrdiagnostics::analyze(log.clone());
        let result = super::shared_faults(&a).unwrap();
        let code = &result["codes"][0];
        assert_eq!(code["source_count"], 5);
        let sources = code["sources"].as_array().unwrap();
        let source = |s: &str| sources.iter().find(|r| r["source"] == s).unwrap();
        assert_eq!(source("hs0 18DAF110")["module_candidate"], "PCM");
        assert_eq!(source("ms0 18DAF180")["module_candidate"], "ACM");
        assert!(source("ms0 18DAF110")["module_candidate"].is_null());
        assert!(super::shared_faults(&rrdiagnostics::inspect_log(log, true)).is_none());
    }

    #[test]
    fn excludes_k_line_ds2_and_generic_faults() {
        let a = rrdiagnostics::analyze(
            "(1) hs0 7E8#075902AFC1400008\n\
                         (2) kwp 87F1105902AFC14000089B\n\
                         (3) ds2 4304A0E7\n\
                         (4) hs0 7E9#044301C140\n\
                         (5) hs0 7E9#075902AFC1410008"
                .into(),
        );
        assert_eq!(a.damaged, 0);
        assert_eq!(a.faults.len(), 4);
        assert!(super::shared_faults(&a).is_none());
    }

    #[test]
    fn limits_and_partial_input_are_independent() {
        let mut log = String::new();
        for suffix in 0..=super::MAX_CODES {
            for id in 0..=super::MAX_SOURCES {
                log.push_str(&format!("(0) hs0 7{id:02X}#075902AFC140{suffix:02X}08\n"));
            }
        }
        log.push_str("(2) hs0 700#075902AFC1400009\n(3) hs0 700#075902AFC1400001\n");
        let mut a = rrdiagnostics::analyze(log);
        let result = super::shared_faults(&a).unwrap();
        assert_eq!(result["code_count"], super::MAX_CODES + 1);
        assert_eq!(result["codes"].as_array().unwrap().len(), super::MAX_CODES);
        assert_eq!(result["omitted"], true);
        assert_eq!(result["incomplete_or_damaged"], false);
        let first = &result["codes"][0];
        assert_eq!(first["source_count"], super::MAX_SOURCES + 1);
        assert_eq!(
            first["sources"].as_array().unwrap().len(),
            super::MAX_SOURCES
        );
        assert_eq!(first["sources"][0]["record_count"], 3);
        assert_eq!(first["sources"][0]["records"][1]["time"], 3.0);
        a.truncated = true;
        assert_eq!(
            super::shared_faults(&a).unwrap()["incomplete_or_damaged"],
            true
        );
    }
}
