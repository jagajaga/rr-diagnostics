use fell::*;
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
