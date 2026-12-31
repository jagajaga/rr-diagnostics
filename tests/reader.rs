#[path = "support/model.rs"]
mod model;
use model::Simulator;
use rrdiagnostics::*;
#[test]
fn interleaved() {
    let a = analyze(include_str!("sample.log").into());
    assert_eq!(a.damaged, 0);
    assert_eq!(a.skipped, 0);
    assert_eq!(a.responders.len(), 3);
    assert_eq!(a.vins.len(), 1);
    assert_eq!(a.samples[0].value, 800.);
    for code in ["P0401", "C1A20-64", "U0140"] {
        assert!(a.events.iter().any(|e| e.contains(code)));
    }
}
#[test]
fn rejects_broken() {
    for bad in [
        "(1) can0 7E8#2241424344454647",
        "(2) can0 7E8#2141424344454647",
        "(0) can1 7E8#2141424344454647",
        "(0) can0 7E8#21",
        "(0) can0 7E8#07FF",
        "(0) can0 7E8#é",
        "(NaN) can0 7E8#0101",
    ] {
        let a = analyze(format!("(0) can0 7E8#1014490201544553\n{bad}"));
        assert!(a.damaged > 0);
        assert!(a.events.is_empty())
    }
    assert_eq!(analyze("(1) can0 7E8#0443020401".into()).skipped, 1)
}
#[test]
fn guarded() {
    let s = Simulator::new("3.6 TDV8".into(), 2008);
    for a in ["clear", "calibrate", "pump", "service", "lights"] {
        assert!(!s.apply(a.into(), 0, vec![0; 4], false))
    }
    assert!(!s.apply("clear".into(), 99, vec![], true));
    assert!(!s.apply("calibrate".into(), 0, vec![21; 4], true));
    assert!(s.apply("pump".into(), 0, vec![], true));
    assert!(!s.apply("calibrate".into(), 0, vec![0; 4], true));
    for _ in 0..10 {
        s.step();
    }
    assert!(s.apply("calibrate".into(), 0, vec![0; 4], true));
    assert!(s.apply("clear".into(), 0, vec![], true));
    assert!(s.snapshot().modules[0].codes.is_empty());
    assert_eq!(s.snapshot().modules[1].codes.len(), 1);
    assert_eq!(lookup("p132b".into()).len(), 3);
}
#[test]
fn catalogue() {
    let diesel = identify("SALLMAM738A123456".into()).unwrap();
    assert!(diesel.dpf);
    assert_eq!(diesel.year, 2008);
    assert_eq!(diesel.engine, "3.6 TDV8");
    assert_eq!(
        identify("SALMF1E40AA123456".into()).unwrap().engine,
        "5.0 V8 SC"
    );
    assert!(identify("SALLMAM732A123456".into()).is_none());
    for y in 2002..=2012 {
        assert!(profiles().iter().any(|p| p.year == y))
    }
}
#[test]
fn gm_reference() {
    let mut raw = vec![
        33, 0, 0xc7, 0x51, 0, 0, 1, 5, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 9, 0, 9, 0,
        0, 0, 7, 0xe8, 4, 0x41, 0x0c, 0x0c, 0x80,
    ];
    assert!(inspect_stream(raw.clone()).contains("7E8#04410C0C80"));
    for i in 0..raw.len() {
        assert!(inspect_stream(raw[..i].into()).starts_with("Unrecognized"))
    }
    raw[2] ^= 1;
    assert!(inspect_stream(raw).starts_with("Unrecognized"));
}
#[test]
fn legacy_and_extended() {
    let valid = "(0) kwp 85F1105801C14008E8";
    let a = analyze(format!("{valid}\n(0) can0 18DAF110#0447010401"));
    assert_eq!(a.damaged, 0);
    assert_eq!(a.responders.len(), 2);
    assert!(a.events[0].contains("U0140"));
    assert!(a.events[1].contains("pending"));
    assert_eq!(analyze(valid.replace("E8", "E9")).damaged, 1);
}
#[test]
fn simulation_actions() {
    let s = Simulator::new("4.4 V8 BMW".into(), 2003);
    assert!(s.snapshot().modules[0].codes.is_empty());
    for action in ["service", "lights"] {
        assert!(s.apply(action.into(), 0, vec![], true))
    }
    let state = s.snapshot();
    assert!(state.lights);
    assert_eq!(state.service, 0);
    assert!(!s.apply("unknown".into(), 0, vec![], true));
}
#[test]
fn no_cross_engine_substitution() {
    assert!(charts(2008, "3.6 TDV8".into(), "".into()).is_none());
    assert!(charts(2006, "4.4 V8 AJ".into(), "".into()).is_none());
    assert!(
        charts(2008, "4.4 V8 AJ".into(), "b0001".into())
            .unwrap()
            .codes
            .contains(&"B0001-13".to_owned())
    );
}

#[test]
fn diagnostic_evidence() {
    let a = analyze("(1) can0 7E8#075902FF132B2209".into());
    assert_eq!(a.faults[0].code, "P132B-22");
    assert_eq!(a.faults[0].status, Some(9));
    assert_eq!(a.packets[0].bytes, [0x59, 2, 255, 0x13, 0x2b, 0x22, 9]);
}
#[test]
fn negative_control() {
    let group = |v: &str| format!("(0) can0 123#{v}\n").repeat(3);
    let changes = correlations([group("00"), group("03"), group("02"), group("03")]).unwrap();
    assert_eq!(changes["candidates"].as_array().unwrap().len(), 1);
    assert_eq!(changes["candidates"][0]["bit_lsb0"], 0);
    assert!(
        correlations([group("00"), group("03"), group("00"), group("00")]).unwrap()["candidates"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
#[test]
fn unknown_payloads_are_investigable() {
    let a = analyze("(1) can1 638#05621234FFFE".into());
    assert_eq!(a.skipped, 1);
    let mut f = Field {
        source: "can1 638".into(),
        prefix: "621234".into(),
        start_bit: 24,
        bits: 16,
        little_endian: false,
        signed: true,
        scale: 0.5,
        bias: 3.,
    };
    assert_eq!(f.series(&a.packets).unwrap(), [(1., 2.)]);
    f.bits = 0;
    assert!(f.series(&a.packets).is_err());
    let raw = inspect_log("(2) can1 638#F03A".into(), true);
    assert!(raw.events.is_empty());
    assert_eq!(raw.damaged, 0);
    f.bits = 8;
    f.start_bit = 4;
    f.little_endian = true;
    f.prefix.clear();
    f.scale = 1.;
    f.bias = 0.;
    f.signed = false;
    assert_eq!(f.series(&raw.packets).unwrap(), [(2., 175.)]);
}

#[test]
fn obd_coverage() {
    let a=analyze("(0) hs0 7E8#1017490A0145434D\n(0.1) hs0 7E8#212D456E67696E65\n(0.2) hs0 7E8#22436F6E74726F6C\n(0.3) hs0 7E8#2300000000000000\n(1) hs0 7E8#024300\n(2) hs0 7E9#0447010401\n(3) hs0 7E8#024A01".into());
    assert!(a.events[0].contains("ECM-EngineControl"));
    assert_eq!(a.skipped, 1);
    assert_eq!(
        summary(&a)["obd_last_reported_counts"],
        serde_json::json!({"hs0 7E8":{"stored":0},"hs0 7E9":{"pending":1}})
    );
    assert_eq!(
        summary(&inspect_log("(1) hs0 7E8#4300".into(), true))["obd_last_reported_counts"],
        serde_json::json!({})
    );
}

#[test]
fn raw_logger_csv() {
    let log = "epoch,seq,ms,id,dlc,data\r\n0,11,245,000007e8,4,03410C00\n0,13,255,000007E8,1,FA\n0,14,256,00000001,2,FF\n0,15,257,20000000,1,AA\n1,0,1,00000001,0,\n";
    let a = inspect_log(log.into(), true);
    assert_eq!(a.packets.len(), 3);
    assert_eq!(a.packets[0].source, "csv0 000007E8");
    assert_eq!(a.packets[0].time, 0.245);
    assert_eq!(a.packets[1].bytes, [0xfa]);
    assert!(a.samples.is_empty() && a.responders.is_empty());
    assert_eq!(a.damaged, 2);
    assert_eq!(a.sequence_gaps, 2);
    assert_eq!(summary(&a)["sequence_gaps"], 2);
    assert!(analyze(log.into()).packets.is_empty());
}

#[test]
#[ignore = "optional external 2010 logger capture"]
fn l322_public_capture() {
    let log = std::fs::read_to_string(std::env::var("RR_2010_CSV").unwrap()).unwrap();
    let a = inspect_log(log, true);
    assert_eq!(a.packets.len(), 51695);
    assert_eq!(a.calendar_candidates.len(), 1);
    let clock = &a.calendar_candidates[0];
    assert_eq!(
        (clock.source.as_str(), clock.frames, clock.minute_rollovers),
        ("csv0 000004D2", 478, 2)
    );
    assert_eq!(clock.last, "2026-12-25 19:52:47");
    assert!(clock.worst_drift_seconds < 0.7);
    assert_eq!(a.damaged, 0);
    assert!(!a.truncated);
    assert_eq!(a.sequence_gaps, 45);
    assert_eq!(summary(&a)["source_count"], 68);
    assert_eq!(summary(&a)["packets_by_source"]["csv0 0000073B"], 382);
    assert_eq!(summary(&a)["packets_by_source"]["csv0 00000733"], 379);
}

#[test]
fn ds2_framing_is_separate() {
    // Synthetic traffic. No vehicle requests are issued.
    let a = analyze("(0.0) ds2 4304A0E7\n(1.0) ds2 12047F69".into());
    assert_eq!(a.packets.len(), 2);
    assert_eq!(a.responders, ["DS2 43"]);
    assert_eq!(a.skipped, 1);
    assert!(a.faults.is_empty());
    assert_eq!(
        summary(&a)["obd_last_reported_counts"],
        serde_json::json!({})
    );
    for bad in ["12047F68", "12057F69", "120311", "12047F6X", "12047F6900"] {
        assert_eq!(analyze(format!("(0) ds2 {bad}")).damaged, 1);
    }
}
#[test]
fn ds2_direction_and_fragmentation() {
    let header = r#"{"event":"session","version":1}"#;
    let chunk = |t: f64, dir: &str, bytes: &str| {
        serde_json::json!({"t":t,"dir":dir,"data":bytes}).to_string()
    };
    let tx = chunk(0., "tx", "12040016");
    let echo = chunk(0.01, "rx", "12040016");
    let reply = chunk(0.1, "rx", "1204A0B6");
    for lines in [
        vec![tx.clone(), echo.clone(), reply.clone()],
        vec![tx.clone(), chunk(0.1, "rx", "120400161204A0B6")],
        vec![
            tx.clone(),
            chunk(0.01, "rx", "12"),
            chunk(0.02, "rx", "04A0B6"),
        ],
        vec![tx.clone(), reply.clone()],
    ] {
        let a = analyze(format!("{header}\n{}", lines.join("\n")));
        assert_eq!(a.damaged, 0);
        assert_eq!(a.packets.len(), 1);
        assert_eq!(a.packets[0].bytes, [0x12, 4, 0xa0, 0xb6]);
        assert_eq!(a.responders, ["DS2 12"]);
        assert!(a.faults.is_empty());
    }
    for tail in [
        echo.clone(),
        format!("{echo}\n{echo}\n{reply}"),
        chunk(0.1, "rx", "1204A0"),
        chunk(0.1, "rx", "1304A0B7"),
        chunk(0.1, "rx", "1204A0B7"),
        chunk(8., "rx", "1204A0B6"),
        chunk(0.1, "rx", "1204A0B600"),
    ] {
        let a = analyze(format!("{header}\n{tx}\n{tail}"));
        assert!(a.damaged + a.skipped > 0 && a.packets.is_empty());
    }
}

#[test]
#[ignore = "optional external BMW serial captures, no L322 data"]
fn ds2_public_recordings() {
    let dir = std::path::PathBuf::from(std::env::var("RR_DS2_FIXTURES").unwrap());
    let scan = analyze(std::fs::read_to_string(dir.join("car-koeo-scan.jsonl")).unwrap());
    assert_eq!(scan.responders, ["DS2 00", "DS2 12", "DS2 44"]);
    assert_eq!(scan.skipped, 12);
    assert!(
        scan.events
            .iter()
            .any(|e| e.contains("DS2 56 · incomplete reply · 13 bytes received · expected 16"))
    );
    assert!(scan.faults.is_empty());
    for (name, lengths) in [("ident", vec![46]), ("dtc", vec![35, 9])] {
        let log = std::fs::read_to_string(dir.join(format!("car-koeo-{name}.jsonl"))).unwrap();
        let a = analyze(log);
        assert_eq!(a.damaged, 0);
        assert_eq!(a.responders, ["DS2 12"]);
        assert_eq!(
            a.packets.iter().map(|p| p.bytes.len()).collect::<Vec<_>>(),
            lengths
        );
        assert!(a.faults.is_empty() && a.samples.is_empty() && a.vins.is_empty());
    }
}

#[test]
fn legacy_profiles() {
    for vin in ["SALLMAM338A123456", "SALMF13409A123456"] {
        assert_eq!(identify(vin.into()).unwrap().engine, "4.2 V8 SC");
    }
    assert!(identify("SALLMAM33AA123456".into()).is_none());
    assert!(breakpoint_note(2004).contains("2004.5"));
    assert!(breakpoint_note(2006).contains("MY07"));
    assert!(breakpoint_note(2008).is_empty());
}

#[test]
fn survey_years_and_confirmation() {
    for year in 2002..=2013 {
        let routes = survey_routes(year);
        assert_eq!(
            routes.len(),
            match year {
                2007..=2009 => 20,
                2010..=2012 => 16,
                _ => 0,
            }
        );
        let engine = profiles()
            .into_iter()
            .find(|p| p.year == year)
            .map(|p| p.engine)
            .unwrap_or_default();
        for serial in [false, true] {
            let control = std::sync::Arc::new(SurveyControl::new());
            let result = survey_capture(year, engine.clone(), serial, false, control.clone());
            assert!(result.note.contains("confirmation") && result.log.is_empty());
            if routes.is_empty() {
                assert!(
                    survey_capture(year, engine.clone(), serial, true, control)
                        .note
                        .contains("No CAN survey")
                )
            } else {
                control.stop();
                assert!(
                    survey_capture(year, engine.clone(), serial, true, control)
                        .note
                        .contains("Stopped by operator")
                )
            }
        }
    }
    for key in [
        "survey-2006",
        "survey-2013",
        "survey-02008",
        "survey-2008-7FF",
        "cdc-survey-2008-7ff",
    ] {
        assert_eq!(jlr_capture(key.into(), true).note, "Unsupported operation");
    }
}
#[test]
fn survey_source_evidence() {
    let log = include_str!("survey.log");
    let a = analyze(log.into());
    let row = |id: &str| a.uds_sources.iter().find(|r| r.source == id).unwrap();
    assert_eq!(a.damaged, 0);
    assert_eq!(a.uds_sources.len(), 4);
    let pcm = row("hs0 18DAF110");
    assert_eq!(pcm.module_candidate.as_deref(), Some("PCM"));
    assert_eq!(pcm.last_record_count, Some(1));
    let rlm = row("hs0 18DAF12B");
    assert_eq!(rlm.module_candidate.as_deref(), Some("RLM"));
    assert_eq!(rlm.last_record_count, Some(0));
    assert_eq!(rlm.status_availability, Some(0x7f));
    let acm = row("ms0 18DAF180");
    assert_eq!(acm.last_record_count, None);
    assert_eq!(acm.last_negative.as_deref(), Some("19 · NRC 31"));
    assert_eq!(acm.module_candidate.as_deref(), Some("ACM"));
    assert_eq!(row("hs0 18DAF118").module_candidate, None);
    assert!(inspect_log(log.into(), true).uds_sources.is_empty());
    assert!(
        analyze(log.replace("hs0", "can0"))
            .uds_sources
            .iter()
            .filter(|x| x.source.starts_with("can0"))
            .all(|r| r.module_candidate.is_none())
    );
    let other = log.replacen("313233343536", "313233343537", 1);
    let mixed = analyze(other);
    assert_eq!(mixed.vins.len(), 2);
    assert!(
        mixed
            .uds_sources
            .iter()
            .all(|r| r.module_candidate.is_none())
    );
    assert_eq!(summary(&mixed)["route_candidates"], serde_json::json!([]));
}

#[test]
fn ibus_separate_from_diagnostic_responses() {
    // Recorded BMW E53 example. See the report for the source and exclusions.
    let msg = "800CE724010031373A343920207F";
    let a = analyze(format!(
        "(?) ibus {msg}\n(12) ibus 3B0580410101FF\n(13) ibus 43038001C1"
    ));
    assert_eq!(a.packets.len(), 3);
    assert_eq!(a.packets[0].time, -1.);
    assert_eq!(a.packets[1].time, 12.);
    assert!(a.responders.is_empty() && a.uds_sources.is_empty() && a.faults.is_empty());
    let r = summary(&a);
    assert!(
        r["display_time_candidates"]["first"]
            .as_str()
            .unwrap()
            .ends_with("17:49")
    );
    assert!(
        r["obd_last_reported_counts"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    for line in [
        format!("(-1) ibus {msg}"),
        format!("(?) ds2 {msg}"),
        format!("(1) ibus {msg}00"),
        format!("(1) ibus {msg} trailing"),
        "(1) ibus 800CE724010031373A343920207E".into(),
        "(1) ibus 4304A0E7".into(),
    ] {
        let a = analyze(line);
        assert!(a.packets.is_empty() && a.damaged == 1);
    }
    if let Ok(path) = std::env::var("RR_E53") {
        let log = std::fs::read_to_string(path).unwrap();
        let a = analyze(log);
        assert_eq!((a.packets.len(), a.damaged), (299, 0));
        assert_eq!(a.clock_input_count, 0);
        assert_eq!(
            a.events.iter().filter(|e| e.contains("time query")).count(),
            3
        );
        assert_eq!(
            a.events
                .iter()
                .filter(|e| e.contains("display time"))
                .count(),
            4
        );
        assert!(
            summary(&a)["display_time_candidates"]["last"]
                .as_str()
                .unwrap()
                .ends_with("17:50")
        );
    }
}

#[test]
fn ibus_clock_reference_formats() {
    // BMW reference examples, not L322 traffic. See TECHNICAL.md.
    for (hex, time, other) in [
        ("3B06804001011AE7", "01:26", None),
        ("3B068040010718E3", "07:24", None),
        ("3B068040010C00F0", "12:00", Some("00:00")),
        ("3B068040018C0070", "12:00", None),
        ("3B068040018B3B4C", "23:59", None),
        ("3B06804001173BD0", "23:59", None),
        ("3B068040010000FC", "00:00", None),
    ] {
        let a = analyze(format!("(?) ibus {hex}"));
        assert_eq!(a.clock_input_count, 1, "{hex}");
        let row = &a.clock_inputs[0];
        assert_eq!(row.entered, time);
        assert_eq!(row.alternative.as_deref(), other);
        assert!(!row.comparison_available && row.seconds.is_none());
        assert!(a.responders.is_empty() && a.faults.is_empty());
        assert!(a.events[0].contains("BMW time input candidate"));
    }
    // Wrong direction, identifier, property, hour, minute and size. Valid XOR.
    for prefix in [
        "80063B4001011A",
        "3B06814001011A",
        "3B06804002011A",
        "3B068040011800",
        "3B068040018000",
        "3B068040018D00",
        "3B06804001013C",
        "3B07804001011A00",
    ] {
        let xor = (0..prefix.len()).step_by(2).fold(0u8, |acc, i| {
            acc ^ u8::from_str_radix(&prefix[i..i + 2], 16).unwrap()
        });
        let a = analyze(format!("(0) ibus {prefix}{xor:02X}"));
        assert_eq!((a.damaged, a.clock_input_count), (0, 0));
    }
    let bad = analyze("(1) ibus 3B06804001011AE6".into());
    assert_eq!((bad.damaged, bad.clock_input_count), (1, 0));
}

#[test]
fn ibus_clock_display_meridiem() {
    for (text, expected) in [
        ("12:01AM", Some("00:01")),
        ("12:01PM", Some("12:01")),
        (" 1:59PM", Some("13:59")),
        ("11:00PM", Some("23:00")),
        ("00:01PM", None),
        ("13:01PM", None),
        ("24:01  ", None),
        ("23:60  ", None),
        ("09:02XX", None),
        (" 1:20  ", None),
    ] {
        let mut frame = vec![0x80, 0x0c, 0xe7, 0x24, 1, 0];
        frame.extend(text.bytes());
        frame.push(frame.iter().fold(0, |a, b| a ^ b));
        let data = frame.iter().map(|b| format!("{b:02X}")).collect::<String>();
        let a = analyze(format!(
            "(0) ibus 3B06804001011AE7\n(1) ibus {data}\n(2) ibus 800CE724010031373A343920207F"
        ));
        assert_eq!(a.damaged, 0);
        assert_eq!(a.clock_inputs[0].after.as_deref(), expected, "{text}");
    }
}

#[test]
fn ibus_clock_pin8_timing_only() {
    let csv = include_str!("fixtures/ibus-clock.csv");
    let a = analyze(csv.into());
    assert_eq!((a.damaged, a.skipped, a.clock_input_count), (0, 0, 1));
    let row = &a.clock_inputs[0];
    assert_eq!(row.before.as_deref(), Some("17:49"));
    assert_eq!(row.after.as_deref(), Some("01:26"));
    assert_eq!((row.pin8_request, row.pin8_reply), (Some(1), Some(3)));
    assert_eq!(row.packet, 2);
    assert_eq!(a.responders, ["DS2 43"]);
    assert!(a.faults.is_empty() && a.uds_sources.is_empty());
    assert!(inspect_log(csv.into(), true).clock_inputs.is_empty());
    for log in [
        csv.replace("4304A0E7", "4304A0E6"),
        csv.replace("0.3,pin8", "0.1,pin8"),
        format!("{csv}\ninvalid"),
        csv.replace("4304A0E7", "43040047"),
        format!("{csv}\n{}", "1,ibus,3B0580410101FF\n".repeat(100000)),
    ] {
        let a = analyze(log);
        assert!(a.truncated || a.damaged > 0);
        let row = &a.clock_inputs[0];
        assert!(!row.comparison_available);
        assert!(
            row.before.is_none()
                && row.after.is_none()
                && row.pin8_request.is_none()
                && row.pin8_reply.is_none()
        );
    }
    let tied = analyze(csv.replace("0.1,pin8", "0.2,pin8"));
    assert!(tied.clock_inputs[0].pin8_request.is_none());
}

#[test]
fn ibus_clock_never_skip_intervening_entries() {
    let a=analyze("(0) ibus 800CE724010031373A343920207F\n(5) ibus 3B06804001011AE7\n(5.1) ibus 3B068040010718E3\n(5.2) ibus 800CE724010020313A3236414D6D".into());
    assert_eq!(a.clock_inputs[0].before.as_deref(), Some("17:49"));
    assert!(a.clock_inputs[0].after.is_none() && a.clock_inputs[1].before.is_none());
    assert_eq!(a.clock_inputs[1].after.as_deref(), Some("01:26"));
    for time in ["0", "5.001", "?"] {
        let a = analyze(format!(
            "(0) ibus 3B06804001011AE7\n({time}) ibus 800CE724010020313A3236414D6D"
        ));
        assert!(a.clock_inputs[0].after.is_none());
    }
    for last in [
        "(1) ibus 3B0580410101FF",
        "(?) ibus 3B0580410101FF",
        "(3) ds2 4304A0E7",
    ] {
        let a = analyze(format!(
            "(0) ibus 3B06804001011AE7\n(2) ibus 800CE724010020313A3236414D6D\n{last}"
        ));
        assert!(!a.clock_inputs[0].comparison_available && a.clock_inputs[0].after.is_none());
    }
    let a = analyze("(?) ibus 3B06804001011AE7\n".repeat(21));
    assert_eq!((a.clock_input_count, a.clock_inputs.len()), (21, 20));
}

#[test]
fn ibus_paired_never_authorizes_transmission() {
    let log = "seconds,channel,frame\n0,ibus,3B0580410101FF\n0.1,pin8-tx,43040047\n0.2,ibus,800CE724010031373A343920207F\n0.3,pin8-rx,4304A0E7\n0.4,ibus,3B0580410101FF";
    let a = analyze(log.into());
    assert_eq!(a.packets.len(), 5);
    assert_eq!(a.responders, ["DS2 43"]);
    assert!(a.faults.is_empty() && a.uds_sources.is_empty());
    assert!(
        a.packets[3]
            .description
            .as_ref()
            .unwrap()
            .contains("I-bus frames in file order · 1")
    );
    assert_eq!(
        summary(&a)["first_50_pin8_windows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(gateway_review(log.into(), 2008, "3.6 TDV8".into()).is_none());
    for bad in [
        "0.3,pin8-rx,43040047",
        "0.3,pin8-rx,4404A0E0",
        "0.1,pin8-rx,4304A0E7",
        "6,pin8-rx,4304A0E7",
        "0.3,pin8-rx,4304A0E0",
        "0.3,unknown,4304A0E7",
    ] {
        let a = analyze(log.replace("0.3,pin8-rx,4304A0E7", bad));
        assert!(a.damaged > 0 && a.responders.is_empty());
        assert_eq!(summary(&a)["first_50_pin8_windows"], serde_json::json!([]));
    }
}

#[test]
fn timeline_markers_are_raw_and_damage_suppresses_comparison() {
    let log = include_str!("timeline.csv");
    assert!(inspect_log(log.replace("stopped", "partial"), true).truncated);
    let a = inspect_log(log.into(), true);
    assert_eq!((a.packets.len(), a.damaged, a.markers.len()), (8, 0, 1));
    assert!(a.faults.is_empty() && a.uds_sources.is_empty() && a.responders.is_empty());
    let m = &a.markers[0];
    assert_eq!((m.number, m.compared, m.changed), (1, 2, 1));
    assert!(m.differences[0].starts_with("hs0 321 · mask 0080000000000000"));
    assert!(analyze(log.into()).packets.is_empty());
    for bad in [
        log.replace("2000000,,end,stopped,,", ""),
        log.replace(",stopped,", ",partial,"),
        log.replace("ms0", "can3"),
        log.replace("00000100", "00000000"),
        log.replace("300000,125", "50,125"),
        log.replace("mark,1", "mark,0"),
        log.replace("4302", "X302"),
        log.replace("hs0,321", "hs0,F01"),
        log.replace("00000100", "00000101"),
        format!("{log}2000000,,end,elapsed,,"),
    ] {
        let failed = inspect_log(bad, true);
        assert!(
            failed.damaged > 0
                || failed.truncated
                || failed.clip_status.as_deref() == Some("partial")
        );
        assert!(failed.markers.iter().all(|m| m.compared == 0));
    }
    let short = inspect_log(log.replace("4383000000000000", "4383"), true);
    assert_eq!(short.markers[0].changed, 0);
}

#[test]
fn session_log_survey_outcome_is_advisory_only() {
    let log = "(0.040) hs0 18DAF110#037F2231\n";
    let note = concat!(
        "USB serial · /dev/cu.private123\n",
        "Incomplete session · Stopped by operator · 1 received frames Cleanup incomplete · privateError\n",
        "2008 · 20 candidate routes · module names unverified\n",
        "1/20 · PBM candidate · hs0 18DAF12A\n",
        "No response in window\nNo verified VIN here · skipped fault request\n",
        "2/20 · PCM candidate · hs0 18DAF110\n",
        "Negative response 31\nNo verified VIN here · skipped fault request\n"
    );
    let saved = annotate_scan(log.into(), note.into(), "survey".into(), 2008);
    assert!(saved.starts_with("# rr-scan-v1 {") && saved.ends_with(log));
    assert!(!saved.contains("private") && !saved.contains("USB"));
    let a = analyze(saved);
    assert!(a.truncated && a.damaged == 0 && a.faults.is_empty());
    assert_eq!(a.packets.len(), 1);
    assert_eq!(a.uds_sources.len(), 1);
    assert_eq!(a.uds_sources[0].source, "hs0 18DAF110");
    let outcome = a.scan_outcome.as_ref().unwrap();
    assert!(outcome.incomplete && outcome.operator_stop && outcome.cleanup_uncertain);
    assert_eq!(outcome.unanswered_windows, 1);
    assert_eq!(outcome.routes_not_reached.len(), 18);
    assert_eq!(outcome.routes_not_reached[0], "hs0 18DAF118");
    assert_eq!(
        outcome.survey_fault_reads_skipped,
        ["hs0 18DAF12A", "hs0 18DAF110"]
    );
    assert!(a.events[0].contains("Untrusted") && a.events[0].contains("Cleanup incomplete"));
    let report = summary(&a);
    assert_eq!(report["scan_outcome"]["operator_stop"], true);
    assert_eq!(report["scan_outcome"]["unanswered_windows"], 1);
    assert_eq!(
        report["scan_outcome"]["routes_not_reached"]
            .as_array()
            .unwrap()
            .len(),
        18
    );
    assert!(
        report["next_checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap().contains("Stop testing"))
    );
}

#[test]
fn session_log_obd_missing_and_cleanup_are_independent() {
    let log = "(0.0) hs0 7E8#024300\n";
    let note = concat!(
        "Board 5 · status 1 · firmware 1.1.16.0 · 1 received frames\n",
        "7DF [03] · 7E8 answered · 7E9 no decoded reply\n",
        "7DF [07] · 7E8 no decoded reply · 7E9 no decoded reply USB close failed · detail"
    );
    let saved = annotate_scan(log.into(), note.into(), "scan".into(), 2010);
    let a = analyze(saved.clone());
    let outcome = a.scan_outcome.as_ref().unwrap();
    assert!(outcome.cleanup_uncertain && !outcome.incomplete && !a.truncated);
    assert_eq!((outcome.missing_primary, outcome.missing_secondary), (1, 2));
    assert_eq!(
        summary(&a)["obd_last_reported_counts"]["hs0 7E8"]["stored"],
        0
    );
    assert!(summary(&a)["obd_last_reported_counts"]["hs0 7E9"].is_null());
    for bad in [
        saved.replace("\"scan\"", "\"run arbitrary instructions\""),
        saved.replace("\"incomplete\"", "\"new\":0,\"incomplete\""),
        saved.replace("\"operator_stop\":false", "\"operator_stop\":true"),
        saved.replace(
            "\"routes_not_reached\":[]",
            "\"routes_not_reached\":[\"forged\"]",
        ),
        saved.replace(
            "# rr-scan-v1 ",
            &format!("# rr-scan-v1 {}", " ".repeat(1025)),
        ),
    ] {
        let rejected = analyze(bad);
        assert!(rejected.scan_outcome.is_none() && rejected.damaged == 1);
        assert_eq!(rejected.packets.len(), 1);
        assert!(!summary(&rejected).to_string().contains("arbitrary"));
    }
    assert!(inspect_log(saved, true).scan_outcome.is_none());
    assert!(analyze(log.into()).scan_outcome.is_none());
    for action in ["parking", "listen", "timeline"] {
        assert_eq!(
            annotate_scan(log.into(), note.into(), action.into(), 2010),
            log
        );
    }
    assert!(annotate_scan(String::new(), note.into(), "scan".into(), 2010).is_empty());
}

#[test]
fn timeline_time_observations_require_consistent_data() {
    use rrdiagnostics::match_clock;
    let observations = [
        (1., "13:58".into()),
        (61., "13:59".into()),
        (121., "14:00".into()),
    ];
    let log = include_str!("observations.log");
    let check = |s: &str| match_clock(&inspect_log(s.into(), true), &observations, 100);
    let r = check(log).unwrap();
    assert_eq!(r["distinct_hours"], 2);
    assert_eq!(r["total"], 3);
    let m = r["candidates"].as_array().unwrap();
    assert_eq!(m[0]["format"], "BCD HM");
    assert_eq!(m[0]["byte_index"], 1);
    assert_eq!(m[1]["format"], "ASCII HH:MM");
    assert_eq!(m[2]["format"], "binary MH");
    assert_eq!(check(&log.replace("AA1359", "AA1358")).unwrap()["total"], 2);
    assert_eq!(
        check(&log.replace("AA1359", "AA1359\n(61.000) hs0 123#AA1358")).unwrap()["total"],
        2
    );
    assert!(check(&log.replace("(61.000)", "(0.0)")).is_err());
    assert!(check(&log.replace("AA1359", "XX")).is_err());
    for bad in ["13:58", "24:00", "02:61", "2:1", "é:12"] {
        let mut obs = observations.clone();
        obs[1].1 = bad.into();
        assert!(match_clock(&inspect_log(log.into(), true), &obs, 100).is_err());
    }
}

#[test]
fn timeline_calendar_rollover_and_negative_controls() {
    let mut log = String::new();
    for t in 0..=12 {
        let stamp = if t < 6 {
            format!("18021D173B{:02X}", 54 + t)
        } else {
            format!("1803010000{:02X}", t - 6)
        };
        log.push_str(&format!("({t}.01) ms0 321#0000{stamp}\n"));
    }
    let raw = inspect_log(log.clone(), true);
    assert_eq!(raw.calendar_candidates.len(), 1);
    let hit = &raw.calendar_candidates[0];
    assert_eq!(
        (hit.frames, hit.minute_rollovers, hit.advances),
        (13, 1, 12)
    );
    assert_eq!(hit.last, "2024-03-01 00:00:06");
    assert!(raw.faults.is_empty() && raw.responders.is_empty());
    assert!(
        inspect_log(log.clone(), false)
            .calendar_candidates
            .is_empty()
    );
    for bad in [
        log.replace("1802", "1702"),
        log.replace("18021D", "18021E"),
        log.replace("173B3B", "173B3C"),
        log.replace("173B3B", "173B37"),
        log.replace("(12.01)", "(13.71)"),
        log.replace("180301000006", "1803010000"),
        log.replace("ms0 321", "kwp 321"),
    ] {
        assert!(inspect_log(bad, true).calendar_candidates.is_empty());
    }
}

#[test]
fn snapshot_evidence_without_live_or_duplicate_faults() {
    let log = include_str!("fixtures/snapshot.log");
    let a = analyze(log.into());
    assert_eq!(
        (a.skipped, a.damaged, a.faults.len(), a.samples.len()),
        (0, 0, 1, 0)
    );
    assert_eq!(a.packets.len(), 4);
    let frame = &a.freeze_frames[0];
    assert_eq!(
        (&frame.source, &frame.code),
        (&a.faults[0].source, &a.faults[0].code)
    );
    assert_eq!(
        (frame.record, frame.status, frame.count, frame.time),
        (1, 9, 2, 0.07)
    );
    assert_eq!(frame.data, [5, 4, 0, 100, 5, 5, 0, 200]);
    assert!(inspect_log(log.into(), true).freeze_frames.is_empty());
    let partial = annotate_scan(
        log.into(),
        "Incomplete session · 8 received frames".into(),
        "snapshot".into(),
        2008,
    );
    let saved = analyze(partial.clone());
    assert!(saved.truncated && saved.scan_outcome.unwrap().incomplete);
    assert_eq!(saved.freeze_frames.len(), 1);
    assert!(snapshot_review(partial, frame.source.clone(), frame.code.clone()).is_empty());
    let clean = annotate_scan(
        log.into(),
        "8 received frames".into(),
        "snapshot".into(),
        2008,
    );
    assert_eq!(analyze(clean).scan_outcome.unwrap().operation, "snapshot");
    let standalone = log.lines().skip(5).collect::<Vec<_>>().join("\n");
    let orphan = analyze(standalone.clone());
    assert_eq!(orphan.freeze_frames.len(), 1);
    assert!(orphan.faults.is_empty() && orphan.samples.is_empty());
    assert!(orphan.uds_sources[0].module_candidate.is_none());
    let many = analyze((standalone + "\n").repeat(35));
    let report = summary(&many);
    assert_eq!(report["freeze_frame_count"], 35);
    assert_eq!(report["freeze_frames"].as_array().unwrap().len(), 32);
}

#[test]
fn snapshot_identity_and_eligibility() {
    let log = include_str!("fixtures/snapshot.log");
    let src = "hs0 18DAF110";
    let review = |s: &str| snapshot_review(s.into(), src.into(), "P132B-22".into());
    assert!(review(log).contains("PCM"));
    assert!(review(include_str!("survey.log")).contains("19 03"));
    assert!(snapshot_review(log.into(), src.into(), "P132B-23".into()).is_empty());
    assert!(snapshot_review(log.into(), "ms0 18DAF110".into(), "P132B-22".into()).is_empty());
    for bad in [
        log.replacen("18DAF110#0759", "18DAF118#0759", 1),
        log.replace("18DAF110", "18DAF111"),
        log.replace("5902AF", "590200"),
        log.replace("2209\n(0.040", "2200\n(0.040"),
        log.replace(
            "2209\n(0.040",
            "2209\n(0.032) hs0 18DAF110#035902AF\n(0.040",
        ),
        format!("{log}junk\n"),
        format!(
            "{log}{}",
            log.replace("343536", "343537")
                .replace("18DAF110", "18DAF118")
        ),
    ] {
        assert_ne!(bad, log);
        assert!(review(&bad).is_empty(), "{bad}");
    }
    for broken in ["210100", "21FF02", "210104"] {
        let a = analyze(log.replace("210102", broken));
        assert!(a.freeze_frames.is_empty() && a.skipped > 0);
    }
    let control = std::sync::Arc::new(SurveyControl::new());
    let attempt = |confirmed| {
        snapshot_capture(
            log.into(),
            src.into(),
            "P132B-22".into(),
            false,
            confirmed,
            control.clone(),
        )
    };
    assert!(attempt(false).note.contains("confirmation"));
    control.stop();
    assert!(attempt(true).note.contains("Stopped by operator"));
}

#[test]
fn display_matching_uses_controls_source_offset_and_return() {
    // Synthetic observations only. The first and last text are identical.
    let obs = [
        (1., "".into()),
        (2., "ONE".into()),
        (3., "TWO".into()),
        (4., "SIX".into()),
        (5., "ONE".into()),
    ];
    let log = "(1) hs0 123#AA000000\n(2) hs0 123#AA4F4E45\n(3) hs0 123#AA54574F\n(4) hs0 123#AA534958\n(5) hs0 123#AA4F4E45";
    let check = |s: &str| match_display(&inspect_log(s.into(), true), &obs, 100);
    let r = check(log).unwrap();
    assert_eq!(r["total"], 1);
    let hit = &r["candidates"][0];
    assert_eq!(hit["byte_index"], 1);
    assert_eq!(hit["source"], "hs0 123");
    assert_eq!(hit["format"], "raw CAN");
    for mutant in [
        log.replace("AA000000", "AA534958"),
        log.replace("AA000000", "AA00"),
        log.replace("(5) hs0", "(5) ms0"),
        log.replace("(4) hs0 123", "(4) hs0 00000123"),
        log.replace("AA534958", "534958AA"),
        log.replace("AA54574F", "AA54574F\n(3.05) hs0 123#AA4F4E45"),
        log.replace("(5) hs0 123#AA4F4E45", "(5) hs0 123#AA54574F"),
    ] {
        assert_eq!(check(&mutant).unwrap()["total"], 0);
    }
    assert!(check(&log.replace("AA54574F", "XX")).is_err());
    assert!(check(&log.replace("(4)", "(2)")).is_err());
    let a = inspect_log(log.into(), true);
    for (i, label) in [
        (0, "TEN"),
        (4, "SIX"),
        (4, "NEW"),
        (3, "ONEPLUS"),
        (3, "伏特"),
        (3, "x\ty"),
        (3, " "),
        (2, "X"),
    ] {
        let mut bad = obs.clone();
        bad[i].1 = label.into();
        assert!(match_display(&a, &bad, 100).is_err());
    }
    assert!(match_display(&a, &obs, 500).is_err());
}

#[test]
fn display_matching_requires_complete_isotp_sequences_inside_windows() {
    let labels = ["ALPHA ONE", "BRAVO TWO", "CHARLIE 3", "ALPHA ONE", ""];
    let mut log = String::new();
    let mut observations = vec![];
    for (i, label) in labels.iter().enumerate() {
        let t = i + 1;
        let payload = if label.is_empty() { "         " } else { label };
        observations.push((t as f64, (*label).to_owned()));
        let hex = payload
            .bytes()
            .map(|b| format!("{b:02X}"))
            .collect::<String>();
        log.push_str(&format!(
            "({t}) ms0 456#100AAF{}\n({t}.05) ms0 456#21{}000000\n",
            &hex[..10],
            &hex[10..]
        ));
    }
    let check = |s: &str| match_display(&inspect_log(s.into(), true), &observations, 100).unwrap();
    let r = check(&log);
    assert_eq!(r["total"], 1);
    assert_eq!(r["candidates"][0]["format"], "ISO-TP hypothesis");
    assert_eq!(r["candidates"][0]["byte_index"], 1);
    for mutant in [
        log.replacen("#21", "#22", 1),
        log.replacen("#100A", "#1009", 1),
        log.replacen("(2.05)", "(2.2)", 1),
        log.replacen("ms0 456#21", "hs0 456#21", 1),
        log.replacen("#100A", "#1041", 1),
        log.replacen("#100A", "#1007", 1),
    ] {
        assert_eq!(check(&mutant)["total"], 0);
    }
}

#[test]
fn timeline_calendar_step_preserves_direction_and_marker() {
    let log = include_str!("fixtures/clockstep.csv");
    let a = inspect_log(log.into(), true);
    assert_eq!(a.calendar_steps.len(), 1);
    let step = &a.calendar_steps[0];
    assert_eq!(step.source, "ms0 321");
    assert_eq!(
        (step.time, step.gap_seconds, step.shift_seconds),
        (14., 1., 60)
    );
    assert_eq!((step.frames_before, step.frames_after), (14, 14));
    assert_eq!((step.marker, step.marker_delta), (Some(1), Some(0.5)));
    assert_eq!(step.before, "2026-12-25 11:25:13");
    assert_eq!(step.after, "2026-12-25 11:26:14");
    assert!(a.calendar_candidates.is_empty() && a.faults.is_empty());
    assert_eq!(summary(&a)["calendar_steps"][0]["shift_seconds"], 60);
    assert!(inspect_log(log.into(), false).calendar_steps.is_empty());
    let back = log
        .replace("190B1A", "190B18")
        .replace("13500000,,mark,1,,\n", "")
        .replace("17000000,17000000", "16500000,,mark,1,,\n17000000,17000000");
    let a = inspect_log(back, true);
    let candidate = &a.calendar_steps[0];
    assert_eq!(
        (
            candidate.shift_seconds,
            candidate.marker,
            candidate.marker_delta
        ),
        (-60, None, None)
    );
    let same = inspect_log(log.replace("190B1A", "190B19"), true);
    assert!(same.calendar_steps.is_empty());
    assert_eq!(same.calendar_candidates.len(), 1);
}

#[test]
fn timeline_calendar_step_rejects_bad_evidence() {
    let log = include_str!("fixtures/clockstep.csv");
    for mutant in [
        log.replace("elapsed", "partial"),
        log.replace("1A0C190B190C", "1A0C190B1A0C"),
        log.replace("1A0C190B1A14", "1A0C190B1A0E"),
        log.replace("1A0C190B1A17", "1A0D190B1A17"),
        log.replace("14000000,14000000,ms0", "14000000,14000000,hs0")
            .replace("15000000,15000000,ms0", "15000000,15000000,hs0"),
        log.lines()
            .filter(|l| !l.starts_with("12000000,") && !l.starts_with("13000000,"))
            .collect::<Vec<_>>()
            .join("\n"),
        log.lines()
            .filter(|l| {
                !l.starts_with("0,")
                    && !l.starts_with("1000000,")
                    && !l.starts_with("2000000,")
                    && !l.starts_with("3000000,")
            })
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(inspect_log(mutant, true).calendar_steps.is_empty());
    }
    let mut csv = "epoch,seq,ms,id,dlc,data\n".to_string();
    for (n, row) in log.lines().filter(|l| l.contains(",ms0,")).enumerate() {
        let data = row.split(',').next_back().unwrap();
        csv.push_str(&format!("0,{n},{n}000,00000321,8,{data}\n"));
    }
    assert_eq!(inspect_log(csv.clone(), true).calendar_steps.len(), 1);
    let gap = inspect_log(csv.replace("0,14,14000", "0,18,14000"), true);
    assert!(gap.sequence_gaps > 0 && gap.calendar_steps.is_empty());
}

#[test]
fn module_parts_separate_text_from_binary_and_preserve_padding() {
    let log = include_str!("fixtures/parts.log");
    let a = analyze(log.into());
    assert_eq!((a.module_parts.len(), a.skipped, a.damaged), (4, 0, 0));
    assert_eq!(a.module_parts[0].value.as_deref(), Some("TEST-100-AA"));
    assert_eq!(a.module_parts[1].role, "Assembly");
    assert_eq!(a.module_parts[2].identifier, "F188");
    assert_eq!(a.module_parts[3].role, "Calibration");
    assert!(a.samples.is_empty() && a.faults.is_empty());
    assert!(inspect_log(log.into(), true).module_parts.is_empty());
    let bytes=analyze("(0) ms0 72F#0762F19141313200\n(1) ms0 72F#0762F112413132FF\n(2) ms0 72F#0762F108410A3231\n(3) ms0 72F#0762F1200000FFFF\n(4) ms0 72F#0762F18941313220\n(5) ms0 72F#0362F111".into());
    assert_eq!(bytes.module_parts.len(), 4);
    assert_eq!(bytes.module_parts[0].hex, "41313200");
    assert_eq!(bytes.module_parts[1].value.as_deref(), Some("A12"));
    assert_eq!(bytes.module_parts[2].value, None);
    assert_eq!(bytes.module_parts[3].value, None);
    assert_eq!(bytes.skipped, 2);
    assert!(!bytes.uds_sources[0].vin_reply && bytes.uds_sources[0].module_candidate.is_none());
}

#[test]
fn module_parts_conflicts_are_per_source_and_identifier() {
    let base = include_str!("fixtures/parts.log");
    let clean = analyze(base.into());
    let plus = format!("{base}(0.15) ms0 18DAF110#0662F111414231\n");
    let extra = analyze(plus.clone());
    assert!(!extra.module_parts.iter().any(|p| p.conflict));
    let comparison = compare_module_parts(&clean, &extra);
    assert_eq!(comparison["counts"]["unverified_source"], 1);
    let conflict = format!("{plus}(0.16) hs0 18DAF110#0662F111414231\n");
    let b = analyze(conflict.clone());
    assert_eq!(summary(&b)["conflicting_part_replies"], 2);
    assert!(b.module_parts[0].conflict && b.module_parts[5].conflict);
    assert!(!b.module_parts[4].conflict && !b.module_parts[1].conflict);
    assert_eq!(compare_module_parts(&clean, &b)["counts"]["conflict"], 1);
    assert!(module_review(conflict, "hs0 18DAF110".into()).is_empty());
    let broken = analyze(base.replace("21542D31", "22542D31"));
    assert!(broken.damaged > 0);
    assert_eq!(compare_module_parts(&clean, &broken)["available"], false);
}

#[test]
fn module_parts_approval_needs_one_local_vin_and_a_known_route() {
    let log = include_str!("survey.log");
    let src = "hs0 18DAF110";
    for key in ["F111", "F191", "F112", "F113", "F188", "F124", "123456"] {
        assert!(module_review(log.into(), src.into()).contains(key));
    }
    for source in [
        "hs0 18DAF118",
        "ms0 18DAF110",
        "hs0 7E8",
        "hs0 18DAF1FF",
        "",
    ] {
        assert!(module_review(log.into(), source.into()).is_empty());
    }
    for bad in [
        format!("{log}{log}"),
        log.replace("2241313233343536", "2241313233343549"),
        log.replacen("2241313233343536", "2241313233343537", 1),
        log.replace("18DAF110", "18DAF111"),
        annotate_scan(
            log.into(),
            "Incomplete session · 13 received frames".into(),
            "parts".into(),
            2008,
        ),
    ] {
        assert!(module_review(bad, src.into()).is_empty());
    }
    let control = std::sync::Arc::new(SurveyControl::new());
    let attempt =
        |confirmed| module_capture(log.into(), src.into(), false, confirmed, control.clone());
    assert!(attempt(false).note.contains("confirmation"));
    control.stop();
    assert!(attempt(true).note.contains("Stopped by operator"));
}

#[test]
fn module_parts_additional_strategy_and_calibration_are_log_only() {
    let source = "hs0 18DAF110";
    let survey = include_str!("survey.log");
    let review = module_review(survey.to_owned(), source.to_owned());
    assert!(review.contains("F188"));
    let mut trace = String::new();
    for (n, (id, expected)) in [
        ("F122", "Software strategy"),
        ("F125", "Calibration"),
        ("F126", "Calibration"),
        ("F108", "Signal configuration"),
        ("F120", "Signal configuration"),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(!review.contains(id));
        trace.push_str(&format!("({n}) {source}#0662{id}413132\n"));
        let a = analyze(trace.clone());
        assert_eq!(a.module_parts.len(), n + 1);
        let p = &a.module_parts[n];
        assert_eq!(
            (p.identifier.as_str(), p.role.as_str(), p.value.as_deref()),
            (id, expected, Some("A12"))
        );
        assert!(!p.conflict);
    }
    let unknown = analyze(trace.replace("F125", "F127"));
    assert_eq!(unknown.skipped, 1);
    assert_eq!(unknown.module_parts.len(), 4);
    assert!(inspect_log(trace, true).module_parts.is_empty());
}

#[test]
fn archive_groups_by_source_and_requires_both_rechecks() {
    let log = include_str!("fixtures/archive.log");
    let a = analyze(log.into());
    let row = &a.snapshot_coverage[0];
    assert!(row.verified);
    assert_eq!((row.listed, row.received), (2, 2));
    assert_eq!(a.faults.len(), 1);
    assert_eq!(a.uds_sources[0].fault_reply_count, 2);
    assert_eq!(a.freeze_frames.len(), 2);
    assert!(inspect_log(log.into(), true).snapshot_coverage.is_empty());
    let pending = log.replace("(0.060)", "(0.055) hs0 18DAF110#037F1978\n(0.060)");
    assert!(analyze(pending).snapshot_coverage[0].verified);
    for changed in [
        log.lines().take(13).collect::<Vec<_>>().join("\n"),
        log.replace("(0.130)", "(0.080)"),
        log.replace(
            "(0.130) hs0 18DAF110#075902AF132B2209",
            "(0.130) hs0 18DAF110#075902AF132B2208",
        ),
        log.replacen("#21132B2302", "#21132B2303", 1),
        log.replace("#21132B2302", "#21132B2201"),
        log.replace("#21132B2302", "#21132B23FF"),
        log.replace("#21020105040078", "#21020205040078"),
        log.replace("(0.130) hs0 18DAF110", "(0.130) hs0 18DAF118"),
        format!("{log}(0.140) hs0 18DAF110#037F1978\n"),
        format!("{log}broken\n"),
        annotate_scan(
            log.into(),
            "Incomplete session · 14 received frames".into(),
            "archive".into(),
            2008,
        ),
        annotate_scan(
            log.into(),
            "14 received frames".into(),
            "snapshot".into(),
            2008,
        ),
    ] {
        let b = analyze(changed.clone());
        assert!(
            !b.snapshot_coverage.is_empty() && b.snapshot_coverage.iter().all(|r| !r.verified),
            "{changed}"
        );
        assert_eq!(compare_archives(&a, &b)["available"], false);
    }
    let partial = analyze(log.lines().take(6).collect::<Vec<_>>().join("\n"));
    assert_eq!(
        partial.snapshot_coverage[0].missing,
        ["P132B-22 #01", "P132B-23 #02"]
    );
    let mismatch = analyze(log.replace("#210201", "#210301"));
    assert_eq!(mismatch.snapshot_coverage[0].unlisted, ["P132B-23 #03"]);
    let empty = analyze(
        log.lines()
            .take(3)
            .chain([
                "(0.030) hs0 18DAF110#035902AF",
                "(0.040) hs0 18DAF110#025903",
                "(0.050) hs0 18DAF110#025903",
                "(0.060) hs0 18DAF110#035902AF",
            ])
            .collect::<Vec<_>>()
            .join("\n"),
    );
    assert!(empty.snapshot_coverage[0].verified);
    assert_eq!(
        compare_archives(&a, &empty)["rows"][0]["state"],
        "only_before"
    );
    assert_eq!(
        compare_archives(&empty, &a)["rows"][1]["state"],
        "only_after"
    );
}

#[test]
fn vin_search_requires_consistent_complete_evidence() {
    let log = include_str!("fixtures/identify.log");
    let a = analyze(log.into());
    let p = vehicle_match(log.into()).unwrap();
    assert_eq!((p.year, p.engine.as_str(), p.dpf), (2008, "3.6 TDV8", true));
    let report = summary(&a);
    assert_eq!(report["vin_search"]["step"], 8);
    assert_eq!(report["vin_search"]["source"], "hs0 18DAF110");
    assert_eq!(report["profile_candidates"][0]["year"], 2008);
    assert!(a.faults.is_empty());
    assert!(inspect_log(log.into(), true).vin_search.is_none());
    let bare = log.split_once('\n').unwrap().1;
    assert!(vehicle_match(bare.into()).is_none());
    let annotated = annotate_scan(
        bare.into(),
        format!("6 received frames\n{}", "No response in window\n".repeat(5)),
        "identify".into(),
        2005,
    );
    assert_eq!(vehicle_match(annotated).unwrap().year, 2008);
    for bad in [
        log.replace("7BC", "123"),
        log.replace("7BC", "75E").replace("ms0 72E", "hs0 7BC"),
        log.replace("2231", "2222"),
        log.replace("2231", "2278"),
        log.replace("hs0 18DAF110#037F2278", "ms0 18DAF152#037F2278"),
        log.replace("hs0 18DAF110", "hs0 7E8"),
        log.replace("373338", "373341"),
        log.replace("53414C", "534149"),
        log.replace("2.550", "NaN"),
        log.replace("windows\":5", "windows\":6"),
        log.replace("incomplete\":false", "incomplete\":true"),
        log.replace("uncertain\":false", "uncertain\":true"),
        log.lines().take(6).collect::<Vec<_>>().join("\n"),
        format!("{log}(3.0) hs0 18DAF110#035902FF\n"),
        format!("{log}{bare}"),
        format!("{log}{}", "\n".repeat(65536)),
    ] {
        let a = analyze(bad.clone());
        assert!(vehicle_match(bad.clone()).is_none(), "{bad}");
        assert!(a.vin_search.as_ref().unwrap().profile.is_none());
        assert_eq!(summary(&a)["profile_candidates"], serde_json::json!([]));
    }
}

// External evidence is intentionally kept out of the shipped application.
#[test]
#[ignore = "set RR_VIN_ROUTES to the pinned jlr-scanner car_number_addresses.json"]
fn vin_search_manifest() {
    let path = std::env::var("RR_VIN_ROUTES").unwrap();
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rows = file["records"].as_array().unwrap();
    let routes = vin_search_routes();
    assert_eq!(routes.len(), 10);
    assert_eq!(rows.len(), routes.len() * 6);
    for (i, (r, g)) in routes.iter().zip(rows.chunks_exact(6)).enumerate() {
        let prefix = format!("car-number-{:02}-{}.", i + 1, r.module.to_lowercase());
        for item in g {
            assert!(item["id"].as_str().unwrap().starts_with(&prefix));
        }
        for item in &g[..5] {
            assert_eq!(item["entity"]["id"], r.module);
        }
        assert_eq!(g[5]["entity"]["id"], "DID-0xF190");
        let address = &g[0]["value"];
        let request = u32::from_str_radix(&r.request_id, 16).unwrap();
        let (bus, id) = r.source.split_once(' ').unwrap();
        assert_eq!(address["request_id"], request);
        assert_eq!(address["response_id"], u32::from_str_radix(id, 16).unwrap());
        assert_eq!(
            address["can_id_format"],
            if request > 0x7ff {
                "extended29_bit"
            } else {
                "standard11_bit"
            }
        );
        let name = match bus {
            "hs0" => "CAN_HS",
            "ms0" => "CAN_MS",
            _ => panic!("unknown bus"),
        };
        assert_eq!(g[1]["value"]["logical_name"], name);
        assert_eq!(g[2]["value"]["value"], name);
        assert_eq!(g[3]["value"]["name"], "ISO14229");
        assert_eq!(
            g[4]["value"]["name"],
            "uds.service22.read_data_by_identifier.read_only"
        );
        assert_eq!(g[4]["value"]["supported"], true);
        assert_eq!(g[5]["value"]["identifier"], "0xF190");
    }
}

#[test]
fn inspection_preserves_module_boundaries_and_original_faults() {
    let log = include_str!("fixtures/inspection.log");
    let a = analyze(log.into());
    assert_eq!((a.skipped, a.damaged), (0, 0));
    let meta = a.scan_outcome.as_ref().unwrap();
    assert_eq!(meta.operation, "inspection");
    assert_eq!(meta.unanswered_windows, 16);
    assert_eq!(a.vins, ["SALLMAM738A123456"]);
    assert_eq!(a.uds_sources.len(), 4);
    assert_eq!(a.module_parts.len(), 15);
    assert_eq!(a.freeze_frames.len(), 2);
    assert_eq!(a.snapshot_coverage.len(), 3);
    let [pcm, rlm, acm] = a.snapshot_coverage.as_slice() else {
        unreachable!()
    };
    assert_eq!(pcm.source, "hs0 18DAF110");
    assert_eq!(acm.source, "ms0 18DAF180");
    for row in [pcm, acm] {
        assert!(row.verified);
        assert_eq!((row.listed, row.received), (1, 1));
        assert_eq!(
            a.uds_sources
                .iter()
                .find(|s| s.source == row.source)
                .unwrap()
                .fault_reply_count,
            2
        );
    }
    assert_eq!(rlm.source, "hs0 18DAF12B");
    assert!(!rlm.verified && rlm.reason.contains("refused"));
    let faults: Vec<_> = a
        .faults
        .iter()
        .map(|f| (f.source.as_str(), f.time))
        .collect();
    assert_eq!(
        faults,
        [
            ("hs0 18DAF110", 1.230),
            ("hs0 18DAF12B", 6.230),
            ("ms0 18DAF180", 12.130)
        ]
    );
    assert_eq!(summary(&a)["fault_count"], 3);
    assert_eq!(compare_archives(&a, &a)["available"], false);
    assert!(inspect_log(log.into(), true).snapshot_coverage.is_empty());

    let silent = analyze(log.replace("(6.240) hs0 18DAF12B#037F1912\n", ""));
    assert!(silent.snapshot_coverage[1].reason.contains("Missing"));
    assert!(silent.snapshot_coverage[2].verified);
    assert_eq!(silent.faults.len(), 3);
}

#[test]
fn inspection_never_uses_another_modules_rechecks() {
    let log = include_str!("fixtures/inspection.log");
    for changed in [
        log.replace(
            "(1.280) hs0 18DAF110#075902AF132B2209",
            "(1.280) hs0 18DAF110#075902AF132B2208",
        ),
        log.replace(
            "(1.270) hs0 18DAF110#065903132B2201",
            "(1.270) hs0 18DAF110#065903132B2202",
        ),
        log.replace("#21010105040064", "#21020105040064"),
        log.replace("(1.290)", "(1.210)"),
        log.replace("#037F2278", "#037F1978"),
        log.replace(
            "(1.310) hs0 18DAF110#037F2231",
            "(1.310) hs0 18DAF110#037F2233",
        ),
        log.replace("0762F11254313031", "0762F11354313031"),
        log.replace("(1.350) hs0 18DAF110#0762F12454313031\n", ""),
    ] {
        let a = analyze(changed.clone());
        assert_eq!((a.skipped, a.damaged), (0, 0));
        assert!(!a.snapshot_coverage[0].verified, "{changed}");
        assert!(a.snapshot_coverage[2].verified, "{changed}");
        assert_eq!(a.faults.len(), 4);
        assert_eq!(a.faults[1].time, 1.280);
        assert_eq!(a.faults[3].source, "ms0 18DAF180");
    }
    let missing = analyze(log.replace("(1.280) hs0 18DAF110#075902AF132B2209\n", ""));
    assert!(!missing.snapshot_coverage[0].verified && missing.snapshot_coverage[2].verified);
    assert_eq!(missing.faults.len(), 3);
}

#[test]
fn inspection_rejects_mixed_vehicles_routes_and_uncertain_logs() {
    let log = include_str!("fixtures/inspection.log");
    let missing_anchor = analyze(
        log.replace(") hs0 18DAF118", ") hs0 18DAF119")
            .replace(") hs0 18DAF110", ") hs0 18DAF118"),
    );
    assert_eq!(missing_anchor.damaged, 0);
    assert_eq!(missing_anchor.snapshot_coverage.len(), 3);
    assert!(
        missing_anchor
            .snapshot_coverage
            .iter()
            .all(|r| !r.verified && r.reason.contains("Missing opening VIN"))
    );
    for changed in [
        log.replacen("#2241313233343536", "#2241313233343537", 1),
        log.replace("ms0 18DAF180", "hs0 18DAF180"),
        log.replace("hs0 18DAF110", "hs0 18DAF119"),
        format!("{log}(13.000) hs0 18DAF110#037F2231\n"),
        log.replace("inspection", "survey"),
        log.replace("incomplete\":false", "incomplete\":true"),
        log.replace("uncertain\":false", "uncertain\":true"),
        log.split_once('\n').unwrap().1.to_owned(),
    ] {
        let a = analyze(changed.clone());
        assert!(
            a.snapshot_coverage.len() >= 2 && a.snapshot_coverage.iter().all(|r| !r.verified),
            "{changed}"
        );
        assert_eq!(a.faults.len(), 5);
    }
}

#[test]
fn media_only_counts_exact_local_sources() {
    let log = include_str!("fixtures/media.log");
    let a = analyze(log.into());
    assert_eq!(a.vins, ["SALLMAM73AA123456"]);
    assert_eq!((a.damaged, a.skipped, a.uds_sources.len()), (0, 0, 3));
    let report = summary(&a);
    assert_eq!(report["route_candidates"].as_array().unwrap().len(), 11);
    let buses = &report["network_evidence"]["can_by_log_interface"];
    assert!(buses.get("hs0").is_none());
    assert_eq!(
        buses["ms0"]["fault_reply"],
        serde_json::json!(["ms0 72F", "ms0 7AC"])
    );
    assert_eq!(
        buses["ms0"]["other_uds_reply"],
        serde_json::json!(["ms0 7D8"])
    );
    assert_eq!(
        buses["ms0"]["no_matching_uds_evidence"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    let candidates = |s: String| {
        analyze(s)
            .uds_sources
            .into_iter()
            .filter_map(|r| r.module_candidate)
            .collect::<Vec<_>>()
    };
    let raw = log.split_once('\n').unwrap().1;
    assert_eq!(candidates(raw.into()), ["ACM", "AAM"]);
    assert_eq!(candidates(raw.replace("ms0 7AC", "hs0 7AC")), ["ACM"]);
    assert_eq!(candidates(raw.replace("ms0 7AC", "ms0 000007AC")), ["ACM"]);
    assert_eq!(
        candidates(
            raw.lines()
                .filter(|l| !l.contains("7AC#") || l.contains("#0759"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
        ["ACM"]
    );
    assert!(candidates(raw.replace("373341", "373338")).is_empty());
    assert!(candidates(raw.replacen("373341", "373338", 1)).is_empty());
    let early = analyze(log.replace("373341", "373338"));
    assert_eq!(summary(&early)["route_candidates"], serde_json::json!([]));
    let bad = analyze(log.replace("ms0 778", "ms0 7E8"));
    assert!(bad.scan_outcome.is_none() && bad.damaged > 0);
}

#[test]
fn obd_freeze_frames_keep_stored_values_out_of_live_data_and_uds() {
    let log = include_str!("fixtures/obd-freeze.log");
    let a = analyze(log.into());
    assert_eq!(a.scan_outcome.as_ref().unwrap().operation, "freeze");
    assert_eq!((a.damaged, a.skipped), (0, 0));
    assert!(a.samples.is_empty() && a.faults.is_empty());
    assert!(a.uds_sources.is_empty() && a.freeze_frames.is_empty());
    assert_eq!(a.obd_frames.len(), 1);
    let frame = &a.obd_frames[0];
    assert!(frame.verified && frame.issue.is_empty());
    assert_eq!(frame.code.as_deref(), Some("P0234"));
    assert_eq!(
        (&*frame.source, frame.number, frame.time),
        ("hs0 7E8", 0, 2.4)
    );
    assert_eq!(frame.readings.len(), 6);
    for (r, (name, value)) in frame.readings.iter().zip([
        ("Engine load %", 80.),
        ("Coolant °C", 80.),
        ("MAP kPa", 165.),
        ("RPM", 1800.),
        ("Speed km/h", 72.),
        ("MAF g/s", 50.),
    ]) {
        assert_eq!((&*r.signal, r.value), (name, value));
        assert_eq!(r.source, frame.source);
        assert!(r.time > frame.time);
    }
    for line in log.lines().skip(1) {
        let reply = analyze(line.into());
        assert_eq!(reply.skipped, 0);
        assert!(reply.packets[0].description.is_some());
        assert!(reply.obd_frames.iter().all(|f| f.code.is_none()));
    }
    assert!(inspect_log(log.into(), true).obd_frames.is_empty());
}

#[test]
fn obd_freeze_frame_identity_uses_bus_id_and_frame_number() {
    let log = "(1) hs0 7E8#054202000130
(1) ms0 7E8#054202000401
(1) hs0 7E9#054202000000
(1) hs0 7E8#054202010107
(1) hs0 18DAF110#054202000112
(2) hs0 7E8#05420C002080
(2) ms0 7E8#0442050050
(2) hs0 7E8#04420B0178
(2) hs0 18DAF110#0542420030D4
(3) hs0 7E8#054202000130
(3) ms0 7E8#054202000401
(3) hs0 7E9#054202000000
(3) hs0 7E8#054202010107
(3) hs0 18DAF110#054202000112
(4) hs0 7E8#04410C0C80";
    let a = analyze(log.into());
    assert_eq!(a.samples.len(), 1);
    assert_eq!(a.samples[0].value, 800.);
    assert_eq!(a.obd_frames.len(), 5);
    for (source, number, code, value) in [
        ("hs0 7E8", 0, "P0130", 2080.),
        ("ms0 7E8", 0, "P0401", 40.),
        ("hs0 7E8", 1, "P0107", 120.),
        ("hs0 18DAF110", 0, "P0112", 12.5),
    ] {
        let f = a
            .obd_frames
            .iter()
            .find(|f| f.source == source && f.number == number)
            .unwrap();
        assert_eq!(f.code.as_deref(), Some(code));
        assert_eq!(f.readings.len(), 1);
        assert_eq!(f.readings[0].value, value);
        assert!(f.verified);
    }
    let empty = a.obd_frames.iter().find(|f| f.source == "hs0 7E9").unwrap();
    assert!(empty.code.is_none() && empty.readings.is_empty() && !empty.verified);
    assert!(empty.issue.contains("no stored frame"));
}

#[test]
fn obd_freeze_frame_invalid_sequences_never_assign_a_trigger() {
    let begin = "(1) hs0 7E8#054202000130";
    let rpm = "(2) hs0 7E8#05420C002080";
    let end = "(3) hs0 7E8#054202000130";
    let good = format!("{begin}\n{rpm}\n{end}");
    assert!(analyze(good.clone()).obd_frames[0].verified);
    for log in [
        format!("{begin}\n{rpm}"),
        format!("{rpm}\n{end}"),
        format!("{begin}\n{rpm}\n{rpm}\n{end}"),
        format!("{good}\n{end}"),
        format!("{good}\n{rpm}"),
        format!("{begin}\n{rpm}\n(3) hs0 7E8#037F0231\n{end}"),
        format!("(0) hs0 7E8#0742000040000000\n{good}"),
        format!("(0) hs0 7E8#0742000000100000\n{good}"),
        format!("{good}\nbroken"),
        format!("{good}\n(4) hs0 7E8#06420C00208000"),
        good.replace("(2)", "(0)"),
        good.replace("0130", "0000"),
        good.replacen("0130", "0131", 1),
        good.replacen("7E8", "7E9", 1),
        good.replacen("hs0", "ms0", 1),
        good.replace("420C00", "420C01"),
        annotate_scan(
            good.clone(),
            "Incomplete session. 3 received frames".into(),
            "freeze".into(),
            2008,
        ),
        annotate_scan(
            good.clone(),
            "Cleanup uncertain. 3 received frames".into(),
            "freeze".into(),
            2008,
        ),
    ] {
        let a = analyze(log.clone());
        assert!(a.obd_frames.iter().any(|f| !f.readings.is_empty()));
        assert!(
            a.obd_frames
                .iter()
                .all(|f| !f.verified && f.code.is_none() && !f.issue.is_empty()),
            "{log}"
        );
    }
    for id in ["7DF", "7E0", "000007E8", "18DA10F1", "18DAF1F1"] {
        assert!(analyze(good.replace("7E8", id)).obd_frames.is_empty());
    }
    let excess = analyze(
        (0..257)
            .map(|i| format!("(1) bus{i} 7E8#054202000130\n"))
            .collect(),
    );
    assert!(excess.truncated && excess.obd_frames.len() == 256);
    let repeated = analyze(format!("{begin}\n{}{end}", format!("{rpm}\n").repeat(17)));
    assert!(repeated.truncated && repeated.obd_frames[0].readings.len() == 16);
}

#[test]
fn obd_freeze_scan_tag_never_substitutes_for_the_advertised_sequence() {
    let log = include_str!("fixtures/obd-freeze.log");
    let remove = |needle: &str| {
        log.lines()
            .filter(|line| !line.contains(needle))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let less = remove("#044204");
    for invalid in [
        less.clone(),
        remove("#074200"),
        log.replace("hs0", "ms0"),
        log.replace("7E8", "7EA"),
        ["00", "02", "04", "05", "0B", "0C", "0D", "10"]
            .into_iter()
            .fold(log.to_string(), |s, id| {
                s.replace(&format!("42{id}00"), &format!("42{id}01"))
            }),
        log.replace("420400CC", "420500CC")
            .replace("42050078", "42040078"),
    ] {
        let a = analyze(invalid);
        assert!(a.scan_outcome.is_some() && !a.obd_frames.is_empty());
        assert!(a.obd_frames.iter().all(|f| f.code.is_none() && !f.verified));
    }
    // A reduced support mask should reduce the expected reply list.
    let subset = analyze(less.replace("58390000", "48390000"));
    assert!(subset.obd_frames[0].verified);
    let untagged = analyze(less.split_once('\n').unwrap().1.into());
    assert!(untagged.obd_frames[0].verified);
}

#[test]
fn obd_freeze_grant_requires_clean_exact_read_and_window_counts() {
    let log = include_str!("fixtures/obd-freeze.log");
    assert!(freeze_log(log.into()));
    let body = log.split_once('\n').unwrap().1;
    let empty = log
        .lines()
        .next()
        .unwrap()
        .replace("secondary\":9", "secondary\":2")
        + "\n(1.0) hs0 7E8#0742000058390000\n(2.0) hs0 7E8#054202000000\n";
    assert!(freeze_log(empty.clone()));
    for wrong in [
        log.replace("secondary\":9", "secondary\":8"),
        log.replace("primary\":0", "primary\":1"),
        log.replace("freeze", "scan"),
        log.replace("uncertain\":false", "uncertain\":true"),
        log.replace("hs0", "can0"),
        body.into(),
        format!("{log}(15.0) hs0 7E8#04410C00FE\n"),
        format!("{log}\n"),
        format!("{empty}(3.0) hs0 7E8#04420B0010\n"),
        log.replace("12.200", "1.200"),
        log.replace("04420B00A5", "04420500A5"),
        log.replace("58390000", "58380000"),
    ] {
        assert!(!freeze_log(wrong.clone()), "{wrong}");
    }
}

const BROADCAST: &str = include_str!("fixtures/configuration-can.log");

#[test]
fn broadcast_candidates_only_in_raw_recordings() {
    let a = inspect_log(BROADCAST.into(), true);
    assert!(a.vins.is_empty() && a.faults.is_empty() && a.responders.is_empty());
    assert!(
        analyze(BROADCAST.into())
            .configuration_broadcasts
            .is_empty()
    );
    let blocks = &a.configuration_broadcasts;
    assert_eq!(blocks.len(), 2);
    let primary = &blocks[0];
    assert_eq!((primary.year, primary.engine.as_str()), (2010, "5.0 V8 SC"));
    assert_eq!(
        (
            primary.repeated,
            primary.minimum_repeats,
            primary.complete_cycles
        ),
        (28, 2, 2)
    );
    assert_eq!(blocks[1].conflicts, [2]);
    assert_eq!(blocks[1].repeated, 35);
    let result = summary(&a)["configuration_broadcasts"].to_string();
    assert!(
        result.contains("ms0 401") && !result.contains("SALLM") && !result.contains("53414C4C")
    );
    let diesel = BROADCAST.replace("024D414D45344141", "024D414D32343841");
    let a = inspect_log(diesel, true);
    assert_eq!(a.configuration_broadcasts.len(), 1);
    assert_eq!(a.configuration_broadcasts[0].year, 2008);
    assert_eq!(a.configuration_broadcasts[0].engine, "3.6 TDV8");
}

#[test]
fn broadcast_2008_diesel_requires_independent_repeats() {
    let source = "hs0 17D1FFF0";
    let ms = "ms0 13DC2080";
    let petrol = BROADCAST.replace("ms0 401", source);
    let hs = petrol.replace("024D414D45344141", "024D414D32343841");
    let other = hs.replace(source, ms);
    for (log, bus) in [(&hs, source), (&other, ms)] {
        let a = inspect_log(format!("# rr-hs-watch-v1\n{log}"), true);
        assert!(a.vins.is_empty() && a.faults.is_empty() && a.responders.is_empty());
        let [block] = a.configuration_broadcasts.as_slice() else {
            panic!()
        };
        assert_eq!(
            (block.source.as_str(), block.year, block.engine.as_str()),
            (bus, 2008, "3.6 TDV8")
        );
        assert_eq!((block.complete_cycles, block.repeated), (2, 28));
        assert_eq!(
            compare_broadcasts(log.clone(), log.clone()).blocks[0].compared_bytes,
            196
        );
        assert!(
            !summary(&a)["configuration_broadcasts"]
                .to_string()
                .contains("SALLM")
        );
    }
    for bad in [
        petrol,
        hs.replace("hs0", "ms0"),
        other.replace("ms0", "hs0"),
        hs.replacen("17D1FFF0#02", "17D1FFF0#04", 1),
        hs.replacen("17D1FFF0#03", "17D1FFF0#00", 1),
        hs.replacen("17D1FFF0#03", "13DC2080#03", 1),
        hs.replacen("17D1FFF0#01", "17D1FFF0#0100", 1),
        hs.replacen("30303030303014", "30303030303114", 1),
        hs.replacen(source, ms, 28),
        format!("# rr-hs-watch-v1\n{hs}# result Incomplete session\n"),
    ] {
        assert!(inspect_log(bad, true).configuration_broadcasts.is_empty());
    }
    assert!(
        !compare_broadcasts(hs.clone(), other.clone())
            .error
            .is_empty()
    );
    assert!(
        !compare_broadcasts(format!("{hs}{other}"), hs)
            .error
            .is_empty()
    );
}

#[test]
fn broadcast_excludes_dissent_missing_and_singles() {
    let other = BROADCAST
        .replace("401#0415", "401#04FF")
        .replace("400#02FF", "400#0207")
        .replacen("ms0 401#05", "hs0 411#05", 1)
        .replace("ms0 401#06", "hs0 411#06");
    let a = inspect_log(other.clone(), true);
    let p = &a.configuration_broadcasts[0];
    assert_eq!(p.singles, [5]);
    assert_eq!(p.missing, [6]);
    assert_eq!((p.complete_cycles, p.minimum_repeats), (0, 0));
    let comparison = compare_broadcasts(BROADCAST.into(), other);
    assert!(comparison.error.is_empty());
    let x = &comparison.blocks[0];
    assert_eq!(x.changed_offsets, [21]);
    assert_eq!(x.excluded_slots, [5, 6]);
    assert_eq!(x.compared_bytes, 182);
    let y = &comparison.blocks[1];
    assert!(y.changed_offsets.is_empty());
    assert_eq!(y.excluded_slots, [2]);
    assert_eq!(y.compared_bytes, 245);
}

#[test]
fn broadcast_rejects_mixed_or_unreliable_sources() {
    for other in [
        BROADCAST.replace("30303030303014", "30303030303114"),
        BROADCAST.replacen("30303030303014", "30303030303114", 1),
        BROADCAST.replace("ms0", "hs0"),
        BROADCAST.replace("401#", "00000401#"),
        BROADCAST.replace("401#01", "401#00"),
        BROADCAST.replacen("401#0415", "401#04", 1),
        BROADCAST.replace("(0.200)", "(0.000)"),
        BROADCAST.lines().take(64).collect::<Vec<_>>().join("\n"),
        format!("{BROADCAST}{}", BROADCAST.replace("ms0", "hs0")),
        format!("{BROADCAST}broken\n"),
        "x".repeat(8 * 1024 * 1024 + 1),
    ] {
        let c = compare_broadcasts(BROADCAST.into(), other);
        assert!(c.blocks.is_empty() && !c.error.is_empty() && !c.error.contains("SALLM"));
    }
    let other = BROADCAST.replace("ms0 400", "hs0 400");
    assert_eq!(compare_broadcasts(BROADCAST.into(), other).blocks.len(), 1);
}

#[test]
#[ignore = "optional pair of original TERRANZ recordings"]
fn broadcast_public_2010_pair() {
    let first = std::fs::read_to_string(std::env::var("RR_2010_EARLY").unwrap()).unwrap();
    let second = std::fs::read_to_string(std::env::var("RR_2010_CSV").unwrap()).unwrap();
    for (log, expected) in [
        (&first, [(407, 8, 28), (422, 9, 36)]),
        (&second, [(402, 11, 28), (427, 8, 35)]),
    ] {
        let a = inspect_log(log.clone(), true);
        assert_eq!(a.configuration_broadcasts.len(), 2);
        for (b, counts) in a.configuration_broadcasts.iter().zip(expected) {
            assert_eq!(b.year, 2010);
            assert_eq!(b.complete_cycles, 0);
            assert_eq!((b.frames, b.minimum_repeats, b.repeated), counts);
        }
    }
    let c = compare_broadcasts(first, second);
    assert_eq!((c.first_gaps, c.second_gaps), (9, 45));
    assert_eq!(c.blocks.len(), 2);
    assert_eq!(c.blocks[0].compared_bytes, 196);
    assert_eq!(c.blocks[1].compared_bytes, 245);
    assert_eq!(c.blocks[1].excluded_slots, [2]);
    assert!(c.blocks.iter().all(|b| b.changed_offsets.is_empty()));
}

#[test]
fn broadcast_isolates_epochs_and_partial_clips() {
    let mut logger = String::from("epoch,seq,ms,id,dlc,data\n");
    let mut timeline = String::from("host_us,adapter_us,bus,id,flags,data\n");
    for (i, line) in BROADCAST.lines().enumerate() {
        let (id, hex) = line
            .split_whitespace()
            .last()
            .unwrap()
            .split_once('#')
            .unwrap();
        logger.push_str(&format!("{},{i},{i},00000{id},8,{hex}\n", i / 64));
        timeline.push_str(&format!("{i},{i},ms0,{id},00000000,{hex}\n"));
    }
    assert!(
        inspect_log(logger, true)
            .configuration_broadcasts
            .is_empty()
    );
    assert!(
        inspect_log(timeline.clone(), true)
            .configuration_broadcasts
            .is_empty()
    );
    timeline.push_str("150,,end,stopped,,\n");
    assert_eq!(
        inspect_log(timeline, true).configuration_broadcasts.len(),
        2
    );
}

#[test]
fn telemetry_checks_the_full_recording_before_sharing() {
    let log = include_str!("fixtures/obd-telemetry.log");
    let a = analyze(log.into());
    let report = summary(&a);
    let tele = &report["obd_telemetry"];
    assert_eq!(tele["windows"], 36);
    assert_eq!(tele["sources"][0]["requested"], 36);
    assert_eq!(tele["samples"].as_array().unwrap().len(), 36);
    let only_rpm = log
        .replace("08100000", "00100000")
        .replace("0341057800000000", "04410C0C80000000");
    assert!(telemetry_log(only_rpm.clone()));
    let (meta, raw) = log.split_once('\n').unwrap();
    let mut reversed = raw.lines().collect::<Vec<_>>();
    reversed.swap(1, 2);
    for invalid in [
        raw.to_string(),
        format!("{meta}\n{}", reversed.join("\n")),
        log.lines().take(37).collect::<Vec<_>>().join("\n"),
        format!("{log}\n# other session"),
        format!("{log}\n(53.000000) hs0 7E8#04410C0C80000000"),
        log.replace("\"obd_windows\"", "\"old\""),
        log.replace("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        log.replace("\"incomplete\":false", "\"incomplete\":true"),
        log.replace("\"missing_secondary\":37", "\"missing_secondary\":36"),
        log.replacen("[1,1,1", "[1,2,1", 1),
        log.replacen("3.800000", "2.400000", 1),
        log.replacen("7E8#0441", "7E9#0441", 1),
        log.replace("08100000", "00100000"),
        only_rpm.replacen("3.800000", "2.399000", 1),
    ] {
        assert_ne!(invalid, log);
        assert!(!telemetry_log(invalid.clone()), "{invalid}");
        assert!(summary(&analyze(invalid))["obd_telemetry"].is_null());
    }
}

#[test]
fn extended_record_checks_exact_fault_and_keeps_repeated_packets() {
    let log = include_str!("fixtures/extended.log");
    let bare = log.split_once('\n').unwrap().1;
    let pending = log
        .replace("(1.200)", "(1.190) hs0 18DAF110#037F2278\n(1.200)")
        .replace("(1.240)", "(1.235) hs0 18DAF110#037F1978\n(1.240)");
    let later = log.replace("18DAF110", "7E8").replace("373338", "373341");
    for rows in [log, bare, &pending, &later] {
        let a = analyze(rows.into());
        assert_eq!((a.skipped, a.damaged, a.faults.len()), (0, 0, 1));
        assert!(a.freeze_frames.is_empty() && a.samples.is_empty());
        assert_eq!(a.uds_sources[0].fault_reply_count, 2);
        let [record] = a.extended_records.as_slice() else {
            panic!("{rows}")
        };
        assert_eq!(record.source, a.faults[0].source);
        assert!(record.matched && record.issue.is_empty(), "{record:?}");
        assert_eq!(record.code, "P132B-22");
        assert_eq!(record.status, 9);
        assert_eq!(record.raw, "010C020B03C804021080");
        assert_eq!(record.occurrences, Some(2));
        assert_eq!(record.cycles_since_last, Some(12));
        assert_eq!(record.passed_since_last, Some(11));
        assert_eq!(record.cycles_since_first, Some(200));
        assert_eq!(record.test_now, Some(-128));
    }
    assert!(inspect_log(bare.into(), true).extended_records.is_empty());
    let partial = analyze(
        log.replace("10105906", "10085906")
            .replace("21010C020B03C804", "210400")
            .replace("(1.260) hs0 18DAF110#22021080\n", ""),
    );
    let one = &partial.extended_records[0];
    assert_eq!(one.occurrences, Some(0));
    assert!(one.cycles_since_first.is_none() && one.test_now.is_none());
}

#[test]
fn extended_record_rejects_spliced_or_unconfirmed_replies() {
    let log = include_str!("fixtures/extended.log");
    for bad in [
        log.replace("18DAF110", "18DAF111"),
        log.replace("53414C", "57414C"),
        log.replace("1.240", "1.225"),
        log.replace("5906132B22", "5906132B23"),
        log.replace("5906132B2209", "5906132B2208"),
        log.replace("132B22", "000000"),
        log.replace("5902AF", "590200"),
        log.replace("18DAF110#0759", "18DAF118#0759"),
        log.replacen("5902AF", "5902FF", 1),
        log.replace("(1.240)", "(1.235) hs0 18DAF110#037F2278\n(1.240)"),
        log.replace("(1.240)", "(1.235) hs0 18DAF110#037F1931\n(1.240)"),
        log.replace("\"operation\":\"extended\"", "\"operation\":\"inspection\""),
        log.replace("\"incomplete\":false", "\"incomplete\":true"),
        log.replace("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        log.replace("\"unanswered_windows\":0", "\"unanswered_windows\":1"),
        log.lines().take(8).collect::<Vec<_>>().join("\n"),
        format!("{log}(1.280) hs0 18DAF110#037F1978\n"),
        format!("{log}corruption\n"),
    ] {
        assert_ne!(bad, log);
        let a = analyze(bad.clone());
        let [r] = a.extended_records.as_slice() else {
            panic!("{bad}")
        };
        assert!(!r.matched && !r.issue.is_empty(), "{bad}");
        assert!(r.occurrences.is_none() && r.cycles_since_last.is_none() && r.test_now.is_none());
        assert_eq!(r.raw, "010C020B03C804021080");
        let lists: Vec<_> = a
            .packets
            .iter()
            .filter(|p| p.bytes.starts_with(&[0x59, 2]))
            .collect();
        if bad.contains("5902AF00000009") {
            assert_eq!(lists.len(), 2);
            assert!(lists.iter().all(|p| p.bytes == [0x59, 2, 0xaf, 0, 0, 0, 9]));
            assert!(a.faults.is_empty());
            assert!(lists.iter().all(|p| {
                p.description
                    .as_deref()
                    .is_some_and(|s| s.contains("Zero identifier [09]") && !s.contains("P0000"))
            }));
        } else {
            assert_eq!(a.faults.len(), lists.len());
        }
    }
}

#[test]
fn extended_record_unknown_or_duplicate_layout_stays_raw() {
    let log = include_str!("fixtures/extended.log");
    for other in [
        log.replace("021080", "020180"),
        log.replace("021080", "020080"),
        log.replace("021080", "02FF80"),
        log.replace("021080", "022880"),
        log.replace("10105906", "100F5906"),
        log.replace("10105906", "065906").replace(
            "(1.250) hs0 18DAF110#21010C020B03C804\n(1.260) hs0 18DAF110#22021080\n",
            "",
        ),
    ] {
        let a = analyze(other);
        let r = &a.extended_records[0];
        assert!(r.matched && !r.issue.is_empty());
        assert!(r.occurrences.is_none() && r.cycles_since_last.is_none() && r.test_now.is_none());
        assert_eq!(a.faults.len(), 1);
    }
    let raw = log.lines().skip(5).take(3).collect::<Vec<_>>().join("\n") + "\n";
    let a = analyze(raw.repeat(35));
    assert!(a.uds_sources[0].module_candidate.is_none() && a.faults.is_empty());
    let report = summary(&a);
    assert_eq!(report["extended_record_count"], 35);
    assert_eq!(report["extended_records"].as_array().unwrap().len(), 32);

    // 6-byte header followed by 28 ISO-TP chunks of 7 bytes, including sequence rollover.
    let mut huge = String::from("(1) hs0 18DAF110#10CA5906132B2209\n");
    for i in 1..=28 {
        huge.push_str(&format!("(1) hs0 18DAF110#2{:X}11223344556677\n", i % 16));
    }
    let a = analyze(huge);
    let r = &a.extended_records[0];
    assert_eq!(r.raw.len(), 384);
    assert!(r.issue.contains("192 bytes") && !r.matched);
}

#[test]
fn address_scan_reports_negative_replies_and_separates_module_identity() {
    let log = include_str!("fixtures/address.log");
    let a = analyze(log.into());
    assert_eq!(a.address_results.len(), 20);
    assert_eq!(a.faults.len(), 3);
    let r = &a.address_results[2];
    assert_eq!(
        (r.module.as_str(), r.identity.as_str(), r.vin_nrc, r.records),
        ("TCM", "refused", Some(0x31), Some(1))
    );
    assert!(r.fault_nrc.is_none());
    assert!(
        a.uds_sources
            .iter()
            .find(|row| row.source == r.source)
            .unwrap()
            .module_candidate
            .is_none()
    );
    assert_eq!(a.address_results[3].vin_nrc, Some(0x22));
    assert_eq!(a.address_results[3].fault_response, "skipped");
    assert_eq!(a.address_results[4].fault_nrc, Some(0x11));
    assert!(a.address_results[4].vin_nrc.is_none());
    assert!(module_review(log.into(), r.source.clone()).is_empty());
    assert!(extended_review(log.into(), r.source.clone(), "U0140-00".into()).is_empty());
    assert!(!extended_review(log.into(), "hs0 18DAF110".into(), "P132B-22".into()).is_empty());
    assert!(inspect_log(log.into(), true).address_results.is_empty());

    let pending = log
        .replace("(2.100)", "(2.090) hs0 18DAF110#037F2278\n(2.100)")
        .replace("(2.900)", "(2.895) hs0 18DAF118#037F1978\n(2.900)");
    assert!(address_log(pending));
    let refused = log
        .replace("037F2231", "037F2211")
        .replace("075902AFC1400008", "037F1931");
    let reply = &analyze(refused).address_results[2];
    assert_eq!(
        (reply.vin_nrc, reply.fault_nrc, reply.records),
        (Some(0x11), Some(0x31), None)
    );
}

#[test]
fn address_scan_rejects_spliced_missing_or_relabelled_replies() {
    let log = include_str!("fixtures/address.log");
    let no_opening = log
        .lines()
        .enumerate()
        .filter(|(i, _)| !(1..=3).contains(i))
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n")
        .replace("windows\":29", "windows\":30");
    // A reply from the differential during the suspension VIN
    // transfer would still leave packets in the expected completion order.
    let splice = log
        .replace("(4.600) hs0 18DAF11A#037F1911\n", "")
        .replace("(9.510)", "(9.505) hs0 18DAF11A#037F1911\n(9.510)");
    assert_eq!(analyze(splice.clone()).damaged, 0);
    for damaged in [
        no_opening,
        splice,
        log.replace("windows\":29", "windows\":28"),
        log.replace("037F2231", "037F2233"),
        log.replace("037F2222", "037F2231"),
        log.replace("037F2231", "037F2278"),
        log.replace("037F1911", "037F1900"),
        log.replace("037F1911", "037F1978"),
        log.replace("2.900", "2.100"),
        log.replace("075902AFC1400008", "075902AFC1400010"),
        log.replace("18DAF118#0759", "18DAF119#0759"),
        log.replace("18DAF118#0759", "18DAF110#0759"),
        log.replace("18DAF180#0759", "18DAF180#075A"),
        log.replace("075902AF132B2209", "075902AF00000009"),
        log.replace("hs0 18DAF119\"", "hs0 18DAF118\""),
        log.replacen("2241313233343536", "2241313233343537", 1),
        log.replace("\"operation\":\"address\"", "\"operation\":\"survey\""),
        log.replace("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        log.replace("\"incomplete\":false", "\"incomplete\":true"),
        format!("{log}(23.6) ms0 18DAF180#035902AF"),
        log.lines().take(14).collect::<Vec<_>>().join("\n"),
    ] {
        assert_ne!(damaged, log);
        assert!(!address_log(damaged.clone()), "{damaged}");
        assert!(analyze(damaged.clone()).address_results.is_empty());
        if damaged.contains("\"operation\":\"address\"") {
            assert!(module_review(damaged, "hs0 18DAF110".into()).is_empty());
        }
    }
}

#[test]
fn body_ds2_rejects_mixed_sessions_and_ambiguous_evidence() {
    let sample = include_str!("fixtures/body.jsonl");
    let a = analyze(sample.into());
    let m = a.body_memory.unwrap();
    assert_eq!(m.faults[0].code, "0x0117");
    assert_eq!(m.faults[1].raw, "3001");
    assert!(a.vins.is_empty() && a.faults.is_empty() && a.heater_faults.is_empty());
    assert!(body_review(sample.into(), 2008, "3.6 TDV8".into()).is_none());
    let reference = sample.replace("synthetic", "reference");
    let review = |s: &str| body_review(s.into(), 2008, "3.6 TDV8".into());
    assert!(
        review(&reference)
            .unwrap()
            .ends_with("ED0400E9  ED050400EC  ED050401ED")
    );
    let rows = reference.lines().collect::<Vec<_>>();
    let passive = [rows[0], rows[5], rows[6], rows[7], rows[8]].join("\n");
    assert_eq!(
        analyze(passive.clone()).body_memory.unwrap().faults.len(),
        2
    );
    assert!(review(&passive).is_none());
    assert!(
        analyze(passive.replace("reference", "recording"))
            .body_memory
            .is_none()
    );
    for (from, to) in [
        ("reference", "incomplete"),
        ("BPM", "FLM"),
        ("BPM", "DSM"),
        ("\"pin\":8", "\"pin\":7"),
        ("DS2", "KWP"),
        ("738A", "73AA"),
        ("738A", "736A"),
        ("SALL", "sall"),
        ("1.0,", "0.01,"),
        ("1.05,", "7.0,"),
        ("0.05,", "0.01,"),
        ("0.01,", "0.01,\"seq\":1,"),
        ("\"module\":", "\"module\":\"BPM\",\"module\":"),
        ("ED05A0024A", "ED05A00048"),
        ("ED050401ED", "ED050402EE"),
        ("ED050401ED", "ED050400EC"),
        ("ED050401ED", "ED050501EC"),
        ("ED09A0021763300103", "ED09A0021763300104"),
        ("ED09A0021763300103", "ED0AA011223344556630"),
    ] {
        let bad = reference.replace(from, to);
        assert_ne!(bad, reference);
        assert!(analyze(bad.clone()).body_memory.is_none(), "{from} -> {to}");
        assert!(review(&bad).is_none());
    }
    for bad in [
        rows[..8].join("\n"),
        format!("{reference}{}\n{}\n", rows[7], rows[8]),
        format!("{}{reference}", " ".repeat(65536)),
    ] {
        assert!(analyze(bad.clone()).body_memory.is_none());
        assert!(review(&bad).is_none());
    }
}

#[test]
fn ibus_clock_matching_excludes_paired_replies_and_keeps_each_command_separate() {
    use rrdiagnostics::match_ibus_clock;
    fn frame(cmd: u8, h: u8, m: u8) -> String {
        let bytes = [0x80u8, 6, 0xe7, cmd, 0x55, h, m];
        let xor = bytes.iter().fold(0, |a, b| a ^ b);
        bytes
            .into_iter()
            .chain([xor])
            .map(|b| format!("{b:02X}"))
            .collect()
    }
    let obs = [
        (1., "23:58".into()),
        (2., "23:59".into()),
        (3., "00:00".into()),
    ];
    let csv = format!(
        "seconds,channel,frame\n0.1,pin8-tx,43040047\n1,ibus,{}\n1.2,pin8-rx,4304A0E7\n2,ibus,{}\n3,ibus,{}\n",
        frame(0x24, 23, 58),
        frame(0x24, 23, 59),
        frame(0x24, 0, 0)
    );
    let check = |data: String| match_ibus_clock(&analyze(data), &obs, 100);
    let result = check(csv.clone()).unwrap();
    assert_eq!(result["ignored_pin8_packets"], 2);
    assert_eq!(result["total"], 1);
    let candidate = &result["candidates"][0];
    assert_eq!(candidate["source"], "I-bus 80 → E7");
    assert_eq!(candidate["format"], "binary HM");
    assert_eq!(candidate["command"], "24");
    assert_eq!(candidate["byte_index"], 1);
    assert_eq!(candidate["frame_byte_index"], 5);
    assert_eq!(
        check(csv.replace(&frame(0x24, 23, 59), &frame(0x25, 23, 59))).unwrap()["total"],
        0
    );
    assert_eq!(
        check(csv.replace(
            "2,ibus,",
            &format!("1.95,ibus,{}\n2,ibus,", frame(0x24, 23, 58))
        ))
        .unwrap()["total"],
        0
    );
    assert!(check(csv.replace("4304A0E7", "4304A0E6")).is_err());
    assert!(check(csv.replace("1.2,pin8-rx,4304A0E7\n", "")).is_err());
    assert!(check(csv.replace("2,ibus,", "0.5,ibus,")).is_err());
    assert!(check(include_str!("observations.log").into()).is_err());
}

#[test]
fn scale29_invalid_replays_keep_frames_without_inventing_default_values() {
    let log = include_str!("fixtures/scale29.log");
    let bare = log.split_once('\n').unwrap().1;
    for changed in [
        log.replacen("414F0000004D", "414F0000004C", 1),
        log.replace("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        log.replace("06415064000000", "06415064010000"),
        log.replace("obd29", "telemetry29"),
        bare.to_lowercase(),
    ] {
        let a = analyze(changed);
        assert!(a.samples.is_empty());
        assert_eq!(a.packets.len(), 12);
        assert_eq!(
            a.events.iter().filter(|e| e.contains("withheld")).count(),
            2
        );
    }
    // A selector on one source should never suppress unrelated sensor data.
    let mixed = "(1) hs0 18DAF110#06414F0000004DAA\n(2) hs0 18DAF110#03410B7FAAAAAAAA\n(3) hs0 18DAF110#044110E290AAAAAA\n(4) hs0 18DAF112#03410B7FAAAAAAAA\n";
    let a = analyze(mixed.into());
    assert_eq!(a.samples.len(), 2);
    assert_eq!(
        (&a.samples[0].source[..], a.samples[0].value),
        ("hs0 18DAF110", 580.0)
    );
    assert_eq!(
        (&a.samples[1].source[..], a.samples[1].value),
        ("hs0 18DAF112", 127.0)
    );
}

#[test]
fn scale29_bounds_and_payload_byte_selection() {
    let log = include_str!("fixtures/scale29.log")
        .replace("414F0000004D", "414FFF00FE01")
        .replace("415064000000", "4150FF000000")
        .replace("03410B7F", "03410BFF")
        .replace("044110E290", "044110FFFF");
    assert!(emissions_log(log.clone()));
    let a = analyze(log.clone());
    assert_eq!((a.samples[0].value, a.samples[1].value), (10.0, 2550.0));
    let zero = analyze(
        log.replace("03410BFF", "03410B00")
            .replace("044110FFFF", "0441100000"),
    );
    assert_eq!((zero.samples[0].value, zero.samples[1].value), (0.0, 0.0));
}
