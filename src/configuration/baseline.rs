//! Check the exact archived bytes in memory. A VIN match can link two records,
//! but cannot authenticate either file or establish a module recovery path.
use super::{MAX_FILE, Result, fingerprint, snapshot_bytes};
use crate::{Analysis, identify, inspect_log};

#[derive(Debug, Default, uniffi::Record)]
pub struct BaselineReview {
    pub error: String,
    pub vehicle: String,
    pub summary_digest: String,
    pub recording_digest: String,
    pub settings: u32,
    pub warning: String,
}

#[uniffi::export]
pub fn baseline_review(
    summary: Vec<u8>,
    digest: String,
    recording: Vec<u8>,
    raw: bool,
) -> BaselineReview {
    review(summary, &digest, recording, raw).unwrap_or_else(|error| BaselineReview {
        error: error.into(),
        ..Default::default()
    })
}

const SINGLE: &str = "No single recognized L322 VIN. Keep this record separate.";
const PARTIAL: &str = "Incomplete or unverified recording. Keep this record separate.";
const MISSING: &str = "Choose a summary or a recording.";
const PAIR: &str =
    "Pairing needs one recognized L322 VIN in each file. Save the records separately.";
const CHANGED: &str = "The summary changed. Open and review it again.";

fn partial(a: &Analysis) -> bool {
    a.truncated
        || a.damaged != 0
        || a.sequence_gaps != 0
        || a.skipped != 0
        || a.vin_search.as_ref().is_some_and(|s| s.profile.is_none())
        || a.scan_outcome.as_ref().is_some_and(|s| {
            s.incomplete
                || s.operator_stop
                || s.cleanup_uncertain
                || !s.routes_not_reached.is_empty()
                || !s.survey_fault_reads_skipped.is_empty()
                || s.discovery_fault_reads_skipped != 0
                || s.missing_primary != 0
                || s.missing_secondary != 0
                || (s.operation == "address" && a.address_results.is_empty())
        })
}

fn review(summary: Vec<u8>, digest: &str, recording: Vec<u8>, raw: bool) -> Result<BaselineReview> {
    if summary.len() as u64 > MAX_FILE || recording.len() as u64 > MAX_FILE {
        return Err("Each file must be at most 8 MiB.");
    }
    let mut result = BaselineReview::default();
    let paired = !summary.is_empty() && !recording.is_empty();
    let summary_vin = if summary.is_empty() {
        if !digest.is_empty() {
            return Err(CHANGED);
        }
        if recording.is_empty() {
            return Err(MISSING);
        }
        None
    } else {
        let snapshot = snapshot_bytes(summary)?;
        if snapshot.report.fingerprint != digest {
            return Err(CHANGED);
        }
        result.summary_digest = snapshot.report.fingerprint;
        result.settings = snapshot.report.settings.len() as u32;
        snapshot.vin
    };

    let vin = if recording.is_empty() {
        summary_vin
    } else {
        result.recording_digest = fingerprint(&recording);
        let text = String::from_utf8(recording).map_err(|_| "Choose a UTF-8 recording.")?;
        let analysis = inspect_log(text, raw);
        if analysis.packets.is_empty() {
            return Err("No recorded packets found. Check the file and recording type.");
        }
        // A raw CAN broadcast or the selected sidebar profile cannot supply
        // a diagnostic VIN. Repeated identical replies count as one VIN.
        let recorded = match analysis.vins.as_slice() {
            [vin] if !raw && identify(vin.clone()).is_some() => Some(vin.clone()),
            _ => None,
        };
        if partial(&analysis) {
            if paired {
                return Err(PARTIAL);
            }
            result.warning = PARTIAL.into();
            None
        } else {
            if paired {
                match (summary_vin, &recorded) {
                    (Some(a), Some(b)) if &a == b => (),
                    (Some(_), Some(_)) => {
                        return Err("The full VINs differ. Save the records separately.");
                    }
                    _ => return Err(PAIR),
                }
            }
            recorded
        }
    };
    if let Some(vin) = vin {
        result.vehicle = format!("{}••••••", &vin[..11]);
    } else if result.warning.is_empty() {
        result.warning = SINGLE.into();
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = include_str!("../../tests/fixtures/ccf.xml");
    const VIN: &str = include_str!("../../tests/fixtures/vin29.log");
    const MASK: &str = "SALLMAM738A••••••";
    const DIGEST: &str = "45872d113bee08b3a468531541b0b85927662420d6c0c095aa0006476102be50";

    fn check(xml: &str, log: &str, raw: bool) -> BaselineReview {
        let digest = if xml.is_empty() {
            String::new()
        } else {
            fingerprint(xml.as_bytes())
        };
        baseline_review(xml.into(), digest, log.into(), raw)
    }

    fn rejected(review: BaselineReview) {
        assert!(!review.error.is_empty(), "{review:?}");
        assert!(review.vehicle.is_empty());
        assert!(review.summary_digest.is_empty());
        assert!(review.recording_digest.is_empty());
        assert_eq!(review.settings, 0);
        assert!(!review.error.contains("123456"));
    }

    #[test]
    fn exact_originals_and_masked_identity() {
        let review = check(XML, VIN, false);
        assert!(review.error.is_empty() && review.warning.is_empty());
        assert_eq!(review.vehicle, MASK);
        assert_eq!(review.settings, 3);
        assert_eq!(review.summary_digest, DIGEST);
        assert_eq!(
            review.recording_digest,
            "27f28a50e1f412b2093aaf5729c69ab926e084a55a0b464c5db6bfde3ee9c47c"
        );
        let xml = check(XML, "", false);
        assert_eq!(xml.vehicle, MASK);
        assert!(xml.recording_digest.is_empty());
        let log = check("", VIN, false);
        assert_eq!(log.vehicle, MASK);
        assert!(log.summary_digest.is_empty());
        let uds = include_str!("../../tests/fixtures/identify.log");
        assert_eq!(check(XML, uds, false).vehicle, MASK);
        let survey = include_str!("../../tests/survey.log");
        assert_eq!(check(XML, survey, false).vehicle, MASK);
    }

    #[test]
    fn original_encoding_and_digest_are_bound() {
        let xml = XML.replace("UTF-8", "UTF-16");
        for little in [true, false] {
            let bytes: Vec<u8> = std::iter::once(0xfeff)
                .chain(xml.encode_utf16())
                .flat_map(|u| {
                    if little {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    }
                })
                .collect();
            let digest = fingerprint(&bytes);
            let result = baseline_review(bytes.clone(), digest.clone(), VIN.into(), false);
            assert_eq!(result.vehicle, MASK);
            assert_eq!(result.summary_digest, digest);
            rejected(baseline_review(bytes, DIGEST.into(), VIN.into(), false));
        }
        for stale in [
            String::new(),
            DIGEST.to_uppercase(),
            fingerprint(VIN.as_bytes()),
        ] {
            rejected(baseline_review(XML.into(), stale, VIN.into(), false));
        }
        rejected(baseline_review(vec![], DIGEST.into(), VIN.into(), false));
        rejected(baseline_review(
            format!("{XML}\n").into(),
            DIGEST.into(),
            VIN.into(),
            false,
        ));
    }

    #[test]
    fn compare_all_seventeen_characters_and_all_replies() {
        let other = XML.replace("123456", "123457");
        assert_eq!(check(&other, "", false).vehicle, MASK);
        rejected(check(&other, VIN, false));
        let survey = include_str!("../../tests/survey.log");
        let mixed = survey.replacen("2241313233343536", "2241313233343537", 1);
        assert_ne!(mixed, survey);
        rejected(check(XML, &mixed, false));
        let ambiguous = check("", &mixed, false);
        assert_eq!(ambiguous.warning, SINGLE);
        assert!(ambiguous.vehicle.is_empty());
        let unknown = XML.replace("SALLMAM738A123456", "");
        assert_eq!(check(&unknown, "", false).warning, SINGLE);
        rejected(check(&unknown, VIN, false));
        let raw = "(0.001) hs0 123#4142434445464748\n";
        assert_eq!(check("", raw, true).warning, SINGLE);
        rejected(check(XML, raw, true));
        let rpm = "(0.001) hs0 7E8#04410C0C80\n";
        assert_eq!(check("", rpm, false).warning, SINGLE);
        rejected(check(XML, rpm, false));
    }

    #[test]
    fn keep_incomplete_evidence_separate_even_with_an_intact_vin() {
        for log in [
            VIN.replace("\"incomplete\":false", "\"incomplete\":true"),
            VIN.replace("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
            VIN.lines().take(8).map(|s| format!("{s}\n")).collect(),
            format!("{VIN}bad line\n"),
            format!("{VIN}(8.000) hs0 7E8#03781234\n"),
        ] {
            assert_ne!(log, VIN);
            rejected(check(XML, &log, false));
            let single = check("", &log, false);
            assert!(single.error.is_empty());
            assert!(single.vehicle.is_empty());
            assert_eq!(single.warning, PARTIAL);
        }
    }

    #[test]
    fn invalid_or_empty_inputs_return_no_partial_report() {
        rejected(check("", "", false));
        rejected(check(XML, "text", false));
        rejected(check(XML, "text", true));
        rejected(check("<other/>", VIN, false));
        rejected(baseline_review(vec![], String::new(), vec![255], false));
        let large = vec![b' '; MAX_FILE as usize + 1];
        rejected(baseline_review(vec![], String::new(), large.clone(), true));
        rejected(baseline_review(large, DIGEST.into(), VIN.into(), false));
    }
}
