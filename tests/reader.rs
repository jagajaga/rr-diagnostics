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
