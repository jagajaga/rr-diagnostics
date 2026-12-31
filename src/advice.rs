//! Offline reasoning helpers. No vehicle requests or action dispatch.
use crate::{Analysis, identify};
use std::collections::{BTreeMap, BTreeSet};

pub const SCOPE: &str = "Snapshot analysis only. VIN profile selection, DTC references, passive response decoding, capture comparisons and USB metadata. No authenticated ECU inventory, direct MCP vehicle reads, writes, flashing, CCF changes or tuning. Unknown services remain unknown. No evidence of a fault is not evidence of health.";

/// Interpretation of a capture, never an address or installed-equipment list.
/// See reports/L322 legacy networks and SDD tables.md for the model-year sources.
fn network_evidence(
    a: &Analysis,
    year: Option<u16>,
    routes: &[crate::CandidateRoute],
) -> serde_json::Value {
    use serde_json::json;
    let serial = |prefix: &str| {
        a.packets
            .iter()
            .filter(|p| p.source.starts_with(prefix))
            .count()
    };
    let mut buses = BTreeMap::new();
    for bus in ["hs0", "ms0"] {
        let mut fault_reply = vec![];
        let mut other_reply = vec![];
        let mut unobserved = vec![];
        for route in routes.iter().filter(|r| {
            r.source
                .split_once(' ')
                .is_some_and(|(name, _)| name == bus)
        }) {
            match a.uds_sources.iter().find(|row| row.source == route.source) {
                Some(row) if row.last_record_count.is_some() => fault_reply.push(&route.source),
                Some(_) => other_reply.push(&route.source),
                None => unobserved.push(&route.source),
            }
        }
        if !fault_reply.is_empty() || !other_reply.is_empty() || !unobserved.is_empty() {
            buses.insert(bus,json!({"fault_reply":fault_reply,"other_uds_reply":other_reply,"no_matching_uds_evidence":unobserved}));
        }
    }
    let (legacy, audio) = match year {
        Some(2002..=2003) => (
            "Separate early DS2 and K-line routes. Verify against the fitted drivetrain and TestBook/T4 records.",
            "Check I-bus equipment and instrument pack routing.",
        ),
        Some(2004) => (
            "Resolve the early and 2004.5 breakpoint before interpreting serial routes.",
            "Check the fitted audio network before choosing I-bus or MOST references.",
        ),
        Some(2005) => (
            "Transition architecture. Check legacy serial routing and build-specific wiring.",
            "Verify MOST fitment and gateway records independently.",
        ),
        Some(2006) => (
            "Both MY06 and MY07 appear in SDD. Check engine, build and DS2 versus KWP variants.",
            "Check the fitted MOST gateway and downstream devices separately.",
        ),
        Some(2007..=2009) => (
            "DS2 via the instrument cluster is outside the CAN survey. Pin 8 operation on the adapter remains unverified.",
            "MOST is outside the survey. An ACM reply cannot establish downstream responses or optical continuity.",
        ),
        Some(2010..=2012) => (
            "Recheck installed equipment. Do not apply earlier DS2 assignments to later CAN addresses.",
            "Check the later MOST equipment and gateway separately. An electrical recording cannot establish optical continuity.",
        ),
        _ => (
            "Need one recognized VIN and build details before selecting legacy references.",
            "Audio network unassigned.",
        ),
    };
    json!({
        "year":year, "can_by_log_interface":buses,
        "ibus_packets":serial("I-bus "),
        "ds2_packets":serial("DS2 "), "k_line_packets":serial("K-line "),
        "legacy":legacy,"audio":audio,
        "limits":"Only recognized UDS records on exact survey sources are counted. A missing match cannot prove a request was made, a module is fitted or a fault exists. Serial counts do not identify modules. No full vehicle verdict.",
        "reference":"https://github.com/jagajaga/rr-diagnostics/blob/main/reports/L322%20legacy%20networks%20and%20SDD%20tables.md"
    })
}

pub fn summary(a: &Analysis) -> serde_json::Value {
    use serde_json::json;
    let mut groups = BTreeMap::<String, (usize, f64, f64)>::new();
    for r in &a.samples {
        let g = groups
            .entry(format!("{} {}", r.source, r.signal))
            .or_insert((0, r.value, r.value));
        g.0 += 1;
        g.1 = g.1.min(r.value);
        g.2 = g.2.max(r.value)
    }
    let profiles: Vec<_> = match &a.vin_search {
        Some(evidence) => evidence.profile.iter().cloned().map(Some).collect(),
        None => a.vins.iter().map(|v| identify(v.clone())).collect(),
    };
    let mut next = BTreeSet::<String>::new();
    if a.sequence_gaps > 0 || a.damaged > 0 || a.skipped > 0 || a.truncated {
        next.insert("Review dropped, unsupported or truncated records and repeat collection before drawing conclusions.".into());
    }
    if let Some(outcome) = &a.scan_outcome {
        if outcome.cleanup_uncertain {
            next.insert("The untrusted journal flags uncertain adapter cleanup. Stop testing and verify the adapter state.".into());
        }
        if outcome.incomplete
            || !outcome.survey_fault_reads_skipped.is_empty()
            || outcome.discovery_fault_reads_skipped > 0
            || outcome.unanswered_windows > 0
            || outcome.missing_primary > 0
            || outcome.missing_secondary > 0
        {
            next.insert("Review reported stops, skipped reads and missing replies before assessing coverage.".into());
        }
    }
    if profiles.len() != 1 || profiles[0].is_none() {
        next.insert(
            "Confirm a single vehicle identity and engine before applying model-specific guidance."
                .into(),
        );
    }
    if a.packets.iter().any(|p| p.source.starts_with("DS2 ")) {
        next.insert("DS2 candidates retain complete frames. Verify the module variant and response meaning. No L322 compatibility is established.".into());
    }
    let mut by_source = BTreeMap::<&str, usize>::new();
    let mut replies = BTreeMap::<&str, BTreeMap<&str, u8>>::new();
    for pkt in &a.packets {
        if a.clip_status.is_none()
            && !pkt.source.starts_with("DS2 ")
            && !pkt.source.starts_with("I-bus ")
            && let [sid @ (0x43 | 0x47 | 0x4a), n, ..] = pkt.bytes.as_slice()
            && pkt.description.is_some()
        {
            let category = match sid {
                0x43 => "stored",
                0x47 => "pending",
                _ => "permanent",
            };
            replies.entry(&pkt.source).or_default().insert(category, *n);
        }
        *by_source.entry(&pkt.source).or_default() += 1;
    }
    let mut timeline = serde_json::Value::Null;
    if a.clip_status.is_some() {
        let count = |prefix: &str| {
            by_source
                .iter()
                .filter(|(k, _)| k.starts_with(prefix))
                .map(|(_, n)| *n)
                .sum::<usize>()
        };
        let (hs, ms) = (count("hs0 "), count("ms0 "));
        timeline = json!({"hs_frames":hs,"ms_frames":ms,
            "first_seconds":a.packets.first().map(|p| p.time),
            "last_seconds":a.packets.last().map(|p| p.time)});
        if hs == 0 || ms == 0 {
            next.insert("At least one CAN bus has no recorded frames. Check the adapter and bus routing before comparing networks.".into());
        }
        next.insert("Raw CAN observations only. Compare independent times and labels. Do not infer a command or ECU health from traffic.".into());
    } else if a.vin_search.is_some() {
        next.insert("VIN search only. Compare the VIN to the vehicle. A fault survey needs a separate approval and a matching profile.".into());
    } else if a
        .scan_outcome
        .as_ref()
        .is_some_and(|s| matches!(s.operation.as_str(), "calibration" | "cal29"))
    {
        if a.calibrations.is_empty() {
            next.insert("No complete calibration result. Review the support masks, replies and identifier recheck before comparing software records.".into());
        } else {
            next.insert("Confirm vehicle and ECU identity independently. Compare each source with a trusted vehicle-specific record. A Mode 09 calibration read does not check fault memory.".into());
            if a.calibrations.iter().any(|row| !row.paired) {
                next.insert("Keep unpaired calibration identifiers and verification numbers separate. One identifier may have several verification numbers.".into());
            }
        }
    } else if a
        .scan_outcome
        .as_ref()
        .is_some_and(|s| s.operation == "readiness29")
    {
        if a.readiness.is_empty() {
            next.insert("No complete readiness result. Review advertised support and the closing mask checks before interpreting status.".into());
        } else {
            next.insert("Compare readiness since clear with the current cycle for each source. An incomplete monitor has no test verdict here. Readiness does not retrieve the codes.".into());
            if a.readiness
                .iter()
                .any(|r| r.mil == Some(true) || r.dtc_count.is_some_and(|n| n > 0))
            {
                next.insert("At least one source reports a lamp request or a nonzero code count. Preserve the readings and obtain separate fault and freeze frame results for the same source.".into());
            }
        }
    } else if let Some(memory) = &a.body_memory {
        if memory.module == "HVAC" {
            next.insert("The candidate HVAC code mask cannot represent 130 of 390 MY07 HVAC codes in SDD 169. Preserve the raw bytes and verify the code against an independent report.".into());
        }
        if memory.origin == "synthetic" {
            next.insert(
                "Synthetic DS2 example. Do not diagnose a vehicle from these records.".into(),
            );
        } else if memory.faults.is_empty() {
            next.insert("The DS2 reply indicated no entries under this layout. Check module identity and coverage independently before drawing conclusions.".into());
        } else {
            next.insert("Verify the DS2 module and vehicle independently. Compare each local number and raw record with the same module's diagnostic report. Preserve leading zeroes and leave unmatched codes unresolved.".into());
        }
    } else if a.faults.is_empty() {
        next.insert("No supported DTC records found. Obtain a full module scan. This cannot exclude faults.".into());
    } else {
        next.insert("Confirm the responding ECU, fault format, status and freeze frame before clearing any memory.".into());
    }
    let year = match profiles.as_slice() {
        [Some(p)] => Some(p.year),
        _ => None,
    };
    if a.scan_outcome
        .as_ref()
        .is_some_and(|s| s.operation == "address")
    {
        if a.address_results.is_empty() {
            next.insert("Address scan incomplete or inconsistent. Review the original replies and adapter journal before assigning faults.".into());
        } else if a
            .address_results
            .iter()
            .any(|r| r.identity != "matched" && r.records.is_some())
        {
            next.insert("Some fault replies came from addresses without a matching VIN. Verify those ECUs independently before using module-specific references.".into());
        }
    }
    let media = a
        .scan_outcome
        .as_ref()
        .is_some_and(|s| s.operation == "media");
    let routes = if media {
        next.insert("Media scan only. Check equipment and the gateway against the vehicle. MS-CAN responses cannot establish optical continuity or the installed MOST inventory.".into());
        year.map(crate::media_routes).unwrap_or_default()
    } else {
        year.map(crate::survey_routes).unwrap_or_default()
    };
    let pam = a
        .packets
        .iter()
        .filter(|p| p.source.starts_with("DS2 "))
        .filter_map(|p| p.description.as_deref())
        .filter(|d| d.starts_with("PAM candidate"))
        .collect::<Vec<_>>();
    let mut display = a
        .packets
        .iter()
        .filter(|p| p.source.starts_with("I-bus "))
        .filter_map(|p| p.description.as_deref())
        .filter(|d| d.starts_with("BMW display time candidate"));
    let first = display.next();
    let last = display.last().or(first);
    let windows = a
        .packets
        .iter()
        .filter_map(|p| p.description.as_deref())
        .filter(|d| d.starts_with("Pin 8 window"))
        .take(50)
        .collect::<Vec<_>>();
    let heater_label = a
        .events
        .iter()
        .find(|line| line.starts_with("AHCM candidate"));
    if heater_label.is_some() {
        next.insert("Check heater identity and the independent DS2 reference. Match local codes only to AHCM. The occurrence byte cannot establish present status.".into());
    }
    if !a.heater_traces.is_empty() {
        next.insert("Confirm heater and model year independently. Compare fan and both disputed bits against a known reference including shutdown. Do not equate missing data with heater off.".into());
    }
    let conflicts = a.module_parts.iter().filter(|p| p.conflict).count();
    if conflicts > 0 {
        next.insert("Conflicting module part bytes. Resolve the vehicle, address and data identifier before matching a procedure.".into());
    }
    let stored = a
        .freeze_frames
        .iter()
        .take(32)
        .map(|f| {
            let n = f.data.len().min(192);
            json!({"source":f.source,"code":f.code,"record":f.record,"status":f.status,
            "received_at":f.time,"identifier_count":f.count,"payload_length":f.data.len(),
            "data_hex":f.data[..n].iter().map(|b|format!("{b:02X}")).collect::<String>(),
            "data_truncated":n!=f.data.len()})
        })
        .collect::<Vec<_>>();
    let mut report = json!({"freeze_frame_count":a.freeze_frames.len(),"freeze_frames":stored,
    "freeze_frame_limits":"UDS 59 04 response candidates. First 32 headers, each with up to 192 payload bytes. Receipt time is not fault time. These records are separate from live readings and fault counts. Check original bytes and vehicle applicability. Missing or unmatched values are unknown.",
    "heater_ds2_label":heater_label,"heater_fault_candidates":a.heater_faults,
    "heater_can_candidates":a.heater_traces.iter().take(20).collect::<Vec<_>>(),
    "heater_limits":"DS2 codes are layout hypotheses from a labelled file. Occurrences are unverified bytes. CAN counts are raw observations matching a 2010 reference. Only paired reads contribute samples. The two status bits disagree. No flame, current condition or 2008 CAN compatibility inferred.","network_evidence":network_evidence(a,year,&routes),"uds_sources":a.uds_sources.iter().take(100).collect::<Vec<_>>(),
    "scan_outcome":a.scan_outcome,
    "scan_outcome_limits":"Untrusted log metadata only. Null means unavailable. Missing primary and secondary count 7E8 and 7E9 windows without a decoded reply. Unanswered windows count UDS timeouts. Routes name candidate reply sources. A route heading cannot confirm transmission. No completeness or vehicle health guarantee.",
    "uds_source_count":a.uds_sources.len(),"route_candidates":routes,
    "uds_limits":"Candidate routes only. uds_sources summarizes replies only. Zero means an explicit empty 59 02 response under its filter. Null means no decoded fault reply. Counts use the last valid positive response. Negative replies include pending responses. Confirm module identity separately.",
    "obd_last_reported_counts":replies.into_iter().take(100).collect::<BTreeMap<_,_>>(),"obd_limits":"Missing categories or sources are unknown. Counts reflect the last decoded reply in capture order.","scope":SCOPE,"packet_count":a.packets.len(),"source_count":by_source.len(),"packets_by_source":by_source.into_iter().take(100).collect::<BTreeMap<_,_>>(),"profile_candidates":profiles,"responder_count":a.responders.len(),"candidate_ids":a.responders.iter().take(100).collect::<Vec<_>>(),
 "fault_count":a.faults.len(),"faults":a.faults.iter().take(100).collect::<Vec<_>>(),"sequence_gaps":a.sequence_gaps,"malformed":a.damaged,"unsupported":a.skipped,"truncated":a.truncated,
 "channels_count_min_max":groups.into_iter().take(100).collect::<BTreeMap<_,_>>(),"next_checks":next,"list_limit":100});
    let telemetry = (!a.telemetry_sources.is_empty()).then(|| json!({
        "windows":crate::wire::monitor::MAX_READS, "sources":a.telemetry_sources,
        "samples":a.samples,
        "limits":"Mode 01 responses in sequential windows, with independent support per source. Adapter receipt times in seconds. No VIN, bank assignment, verified ECU identity or cause inferred. Windows exclude the initial support read and include optional mask and scale checks. Per-source counts cover measurements only."
    }));
    let recording = json!({
        "body_memory":a.body_memory,
        "body_memory_limits":"DS2 layout candidates only. Null means no complete supported exchange. An empty faults array means an explicit empty reply under this layout. Module, profile and origin rely on untrusted file labels. Local codes are excluded from fault_count. Bits and counts cannot establish a current or cleared fault.",
        "address_results":a.address_results,
        "address_limits":"Only complete, consistent address scans. Empty list means unavailable. Module names describe candidate routes. Matched means this address returned the same VIN. A fault reply alone cannot identify the ECU. Zero records means an empty reply under mask AF. Silent, refused and skipped reads leave the count unknown.",
        "obd_telemetry":telemetry,
        "calibrations":a.calibrations,
        "calibration_limits":"OBD Mode 09 emissions software observations only. Empty list means no complete calibration result. Pair identifiers and CVNs by index provisionally only within a single source when paired is true. Preserve leading zeroes. The data cannot establish ECU identity, authenticity, tuning status or compatibility.",
        "vin_search":a.vin_search,
        "obd_frame_count":a.obd_frames.len(),
        "obd_frames":a.obd_frames.iter().take(32).collect::<Vec<_>>(),
        "obd_frame_limits":"Service 02 saved conditions. First 32 groups by source and frame number. Verified means matching trigger replies around distinct recorded values only. Timestamps are reception times. No live values, physical validation, current fault status or vehicle identity implied. Check issue before using any group.",
        "extended_record_count":a.extended_records.len(),
        "extended_records":a.extended_records.iter().take(32).collect::<Vec<_>>(),
        "extended_limits":"First 32 UDS 59 06 replies, up to 192 raw bytes each after status. Matched requires one known route, the same code and status in unchanged opening and closing fault lists. Counter names, scales and signed test value are unverified layout candidates. Null means unknown. No fault time, current failure or cause inferred.",
        "snapshot_coverage_total":a.snapshot_coverage.len(),
        "snapshot_coverage":a.snapshot_coverage.iter().take(20).collect::<Vec<_>>(),
        "snapshot_coverage_limits":"First 20 sources, up to 32 missing and 32 unlisted keys each. Verified means matching fault and index rechecks in a single recording. Other reads may cover only one fault. No proof of hardware identity, record layout or vehicle health.",
        "module_part_count":a.module_parts.len(),
        "conflicting_part_replies":conflicts,
        "module_parts":a.module_parts.iter().take(100).collect::<Vec<_>>(),
        "module_part_limits":"First 100 untrusted response candidates. Hex retains padding. Check UDS source and VIN. Missing or conflicting values cannot establish a fitted part. No firmware compatibility or update status inferred.",
    "timeline":timeline,"calendar_steps":a.calendar_steps,"step_limits":"Up to 20 changes between stable calendar runs. Approximate shift excludes elapsed host time. A marker within two seconds is a timing comparison only. No cause, dashboard association or command inferred.",
    "configuration_broadcasts":a.configuration_broadcasts,"broadcast_limits":"Raw CAN hypotheses only. Profile from repeated VIN fragments, no authentication. Slots start at 1. Consecutive numbered runs do not establish atomicity. Gaps are unknown. No setting, ownership or write inferred.",
    "calendar_candidates":a.calendar_candidates,"calendar_limits":"Binary YY MM DD hh mm ss hypothesis at offsets 2 through 7 in raw data. At most 20 sources. Sequence gaps remain unknown. Cannot determine direction, clock ownership or a setting operation.","clip_status":a.clip_status,"event_markers":a.markers,"marker_limits":"Host observation times. Stable bit differences within one second either side, with at least two samples per side. First 20 sources per marker. No causal inference.","first_50_pin8_windows":windows,"parking_aid_candidates":pam,"display_time_candidates":{"first":first,"last":last,"limits":"BMW reference only. These display updates establish neither an L322 clock command nor a diagnostic route."}});
    if !a.readiness.is_empty()
        && a.scan_outcome
            .as_ref()
            .is_some_and(|s| s.operation == "readiness29")
    {
        report["readiness29"] = json!({
            "sources": a.readiness,
            "limits": "Mode 01 status only. Keep sources separate. Null or absent readings are unknown. Monitor completion cannot prove a pass. Counts are separate from fault_count. No ECU identity, physical validation or inspection verdict."
        });
    }
    if a.exchange_count > 0 {
        report["observed_exchanges"] = json!({
            "count": a.exchange_count,
            "selected_20": a.selected_exchanges(),
            "limits": "Raw CAN hypotheses only. Prefer event proximity, then non-read services, then closest time. Times in seconds. marker_delta is request start minus marker time. calendar_delta is calendar step minus final reply time. Readback compares recorded bytes only. No proof of device identity, effect, persistence or clock control. Never replay."
        });
    }
    if let Some(evidence) = &a.dashboard_evidence {
        report["dashboard_evidence"] = json!(evidence);
    }
    if a.clock_input_count > 0 {
        report["ibus_clock_inputs"] = json!({
            "count": a.clock_input_count,
            "first_20": a.clock_inputs,
            "limits": "BMW reference candidates only. Zero-based packet offsets. Display readings within 5 seconds and enclosing pin 8 exchanges are timing evidence only. Null means missing or withheld. No proof of acceptance, forwarding, hand movement or L322 compatibility."
        });
    }
    if let (Some(fields), serde_json::Value::Object(extra)) = (report.as_object_mut(), recording) {
        fields.extend(extra);
    }
    report
}

/// Generic field hypothesis. Big-endian fields count bits from the MSB,
/// little-endian from the LSB. Neither assumes a DBC start-bit convention.
#[derive(serde::Deserialize, serde::Serialize, uniffi::Record, Debug)]
#[cfg_attr(feature = "mcp", derive(rmcp::schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub source: String,
    pub prefix: String,
    pub start_bit: u32,
    pub bits: u8,
    pub little_endian: bool,
    pub signed: bool,
    pub scale: f64,
    pub bias: f64,
}
#[cfg(feature = "mcp")]
use rmcp::schemars;
impl Field {
    pub fn series(&self, packets: &[crate::Packet]) -> Result<Vec<(f64, f64)>, String> {
        let h = self.prefix.trim();
        if !h.is_ascii()
            || h.len() % 2 != 0
            || h.len() > 128
            || !h.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Use an even-length hexadecimal prefix or an empty string".into());
        }
        if !(1..=32).contains(&self.bits)
            || self.start_bit > 32759
            || !self.scale.is_finite()
            || !self.bias.is_finite()
        {
            return Err("Invalid field bounds or scaling".into());
        }
        let prefix: Vec<_> = (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
            .collect();
        let mut points = vec![];
        for p in packets
            .iter()
            .filter(|p| p.time >= 0. && p.source == self.source && p.bytes.starts_with(&prefix))
        {
            let start = self.start_bit as usize;
            let width = self.bits as usize;
            if start + width > p.bytes.len() * 8 {
                continue;
            }
            let mut v = 0i64;
            for i in 0..width {
                let n = start + i;
                let b = p.bytes[n / 8];
                if self.little_endian {
                    v |= i64::from((b >> (n % 8)) & 1) << i
                } else {
                    v = (v << 1) | i64::from((b >> (7 - n % 8)) & 1)
                }
            }
            if self.signed && v >= 1i64 << (width - 1) {
                v -= 1i64 << width
            }
            let value = v as f64 * self.scale + self.bias;
            if !value.is_finite() {
                return Err("Field scaling overflow".into());
            }
            points.push((p.time, value));
        }
        Ok(points)
    }
}

#[uniffi::export]
pub fn preview_field(field: Field, packets: Vec<crate::Packet>) -> Vec<crate::Reading> {
    field
        .series(&packets)
        .unwrap_or_default()
        .into_iter()
        .map(|(time, value)| crate::Reading {
            state: None,
            source: field.source.clone(),
            signal: "Unverified field".into(),
            time,
            value,
        })
        .collect()
}

/// Only compare part bytes at the same address with independent VIN evidence
/// from that address in both recordings. Missing replies carry no part value.
pub fn compare_module_parts(before: &Analysis, after: &Analysis) -> serde_json::Value {
    use serde_json::json;
    let eligible = |a: &Analysis| {
        a.vins.len() == 1
            && !a.truncated
            && a.damaged == 0
            && a.skipped == 0
            && a.sequence_gaps == 0
            && !a
                .scan_outcome
                .as_ref()
                .is_some_and(|s| s.incomplete || s.cleanup_uncertain)
    };
    if !eligible(before) || !eligible(after) || before.vins != after.vins {
        return json!({"available":false,"reason":"Need two clean scans with the same single observed VIN."});
    }
    fn keyed(a: &Analysis) -> BTreeMap<(&str, &str), &crate::ModulePart> {
        a.module_parts
            .iter()
            .map(|p| ((p.source.as_str(), p.identifier.as_str()), p))
            .collect()
    }
    let a = keyed(before);
    let b = keyed(after);
    let keys = a.keys().chain(b.keys()).copied().collect::<BTreeSet<_>>();
    let routes = |a: &Analysis| {
        a.uds_sources
            .iter()
            .filter(|s| s.vin_reply && s.module_candidate.is_some())
            .map(|s| s.source.clone())
            .collect::<BTreeSet<_>>()
    };
    let first = routes(before);
    let second = routes(after);
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut rows = vec![];
    for &(source, id) in &keys {
        let left = a.get(&(source, id));
        let right = b.get(&(source, id));
        let state = if left.is_some_and(|p| p.conflict) || right.is_some_and(|p| p.conflict) {
            "conflict"
        } else if !first.contains(source) || !second.contains(source) {
            "unverified_source"
        } else {
            match (left, right) {
                (Some(x), Some(y)) if x.hex == y.hex => "same_bytes",
                (Some(_), Some(_)) => "different_bytes",
                _ => "missing_reply",
            }
        };
        *counts.entry(state).or_default() += 1;
        if rows.len() < 100 {
            rows.push(json!({"source":source,"identifier":id,"state":state,
                "before_hex":left.filter(|p|!p.conflict).map(|p|&p.hex),
                "after_hex":right.filter(|p|!p.conflict).map(|p|&p.hex)}));
        }
    }
    json!({"available":true,"total":keys.len(),"counts":counts,"rows":rows,"limit":100,
           "limits":"Only same_bytes and different_bytes compare matched sources. Differences include padding. No software ordering, replacement, programming success or compatibility inferred."})
}

/// Only compare bounded collections with matching VIN, source and fault mask.
pub fn compare_archives(before: &Analysis, after: &Analysis) -> serde_json::Value {
    use serde_json::json;
    fn identity(a: &Analysis) -> Option<(&str, &str, u8)> {
        let [vin] = a.vins.as_slice() else {
            return None;
        };
        let [row] = a.snapshot_coverage.as_slice() else {
            return None;
        };
        let [source] = a.uds_sources.as_slice() else {
            return None;
        };
        if !row.verified || source.source != row.source {
            return None;
        }
        Some((vin, &row.source, source.status_availability?))
    }
    let id = identity(before);
    if id.is_none() || id != identity(after) {
        return json!({"available":false,"reason":"Need matching VIN, source and status availability with both rechecks in each recording."});
    }
    fn keyed(a: &Analysis) -> BTreeMap<(&str, u8), &crate::FreezeFrame> {
        a.freeze_frames
            .iter()
            .map(|f| ((f.code.as_str(), f.record), f))
            .collect()
    }
    let left = keyed(before);
    let right = keyed(after);
    let keys = left
        .keys()
        .chain(right.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    let mut rows = vec![];
    for key in keys {
        let state = match (left.get(&key), right.get(&key)) {
            (Some(x), Some(y)) => {
                match (x.data != y.data || x.count != y.count, x.status != y.status) {
                    (true, true) => "payload_and_status_changed",
                    (true, false) => "payload_changed",
                    (false, true) => "status_changed",
                    (false, false) => "unchanged",
                }
            }
            (Some(_), None) => "only_before",
            _ => "only_after",
        };
        rows.push(json!({"code":key.0,"record":key.1,"state":state,
            "before_status":left.get(&key).map(|f|f.status),"after_status":right.get(&key).map(|f|f.status)}));
    }
    json!({"available":true,"source":before.snapshot_coverage[0].source,"rows":rows,
        "limits":"Compares full stored bytes and status by DTC, suffix and record number. A reused slot may represent another event. Differences cannot establish repair or erasure."})
}
