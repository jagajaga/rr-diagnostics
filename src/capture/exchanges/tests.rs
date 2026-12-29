// Artificial traffic only. No transport is opened in this module.
use crate::{Analysis, capture::timeline::recording, inspect_log};
use std::fmt::Write as _;

const CLIP: &str = include_str!("../../../tests/fixtures/exchanges.csv");
const READ: &str = "(0.0) hs0 720#0322A123\n(0.1) hs0 728#0462A123CD\n";

fn raw(s: &str) -> Analysis {
    let a = inspect_log(s.to_owned(), true);
    assert!(!a.truncated && a.damaged == 0 && a.skipped == 0, "{s}");
    assert_eq!(a.exchange_count.min(100) as usize, a.exchanges.len());
    a
}

fn no_match(s: &str) {
    assert_eq!(raw(s).exchange_count, 0, "{s}");
}

fn near(value: f64, expected: f64) {
    assert!((value - expected).abs() < 1e-8, "{value} != {expected}");
}

#[test]
fn raw_clip_and_joined_stream_agree_without_claiming_effect() {
    for a in [raw(CLIP), recording(CLIP).unwrap()] {
        assert_eq!(a.exchange_count, 3);
        assert!(a.faults.is_empty() && a.uds_sources.is_empty() && a.vins.is_empty());
        let [write, read, routine] = a.exchanges.as_slice() else {
            panic!("expected three distinct exchanges")
        };
        assert_eq!(write.bus, "ms0");
        assert_eq!(write.request_id, "18DA60F1");
        assert_eq!(write.reply_id, "18DAF160");
        assert_eq!(write.service, "2E");
        assert_eq!(write.identifier, "A123");
        assert!(write.control.is_empty());
        assert_eq!(write.outcome, "Positive");
        assert_eq!(write.pending, 1);
        assert_eq!(write.readback, "Matched");
        near(write.started, 13.51);
        near(write.finished, 13.65);
        assert_eq!(write.marker, Some(1));
        near(write.marker_delta.unwrap(), 0.01);
        assert_eq!(write.calendar_source.as_deref(), Some("ms0 321"));
        near(write.calendar_delta.unwrap(), 0.35);
        assert_eq!(read.service, "22");
        assert_eq!(read.outcome, "Positive");
        near(read.finished, 13.74);
        assert_eq!(routine.service, "31");
        assert_eq!(routine.identifier, "B987");
        assert_eq!(routine.control, "01");
        assert_eq!(routine.outcome, "Negative 31");
        assert_eq!(routine.bus, "hs0");
        assert!(routine.readback.is_empty() && read.readback.is_empty());
    }
}

#[test]
fn damaged_or_incomplete_capture_cannot_supply_a_pair() {
    for log in [
        CLIP.replace("elapsed", "partial"),
        CLIP.replace("28000000,,end,elapsed,,\n", ""),
        CLIP.replace("00000100", "00000000"),
        format!("{CLIP}{CLIP}"),
        format!("{READ}bad line\n"),
    ] {
        let a = inspect_log(log.clone(), true);
        assert!(a.truncated || a.damaged != 0);
        assert_eq!(a.exchange_count, 0);
        assert!(a.exchanges.is_empty());
        assert!(recording(&log).is_none());
    }
    for log in [READ, CLIP] {
        assert!(inspect_log(log.into(), false).exchanges.is_empty());
    }
    no_match(&format!("{READ}(0.05) hs0 123#00\n"));
}

#[test]
fn time_distances_are_signed_and_bounded() {
    let shifted = CLIP
        .replace("13500000,,mark,1,,\n", "")
        .replace("14000000,14000000", "13900000,,mark,1,,\n14000000,14000000");
    let a = raw(&shifted);
    near(a.exchanges[0].marker_delta.unwrap(), -0.39);
    let late = CLIP.replace(
        "28000000,,end",
        "27100000,27100000,hs0,720,00000000,0322A123\n27200000,27200000,hs0,728,00000000,0462A123CD\n28000000,,end",
    );
    let a = raw(&late);
    assert_eq!(a.exchange_count, 4);
    let last = &a.exchanges[3];
    assert!(last.marker.is_none() && last.marker_delta.is_none());
    assert!(last.calendar_source.is_none() && last.calendar_delta.is_none());
}

#[test]
fn route_is_physical_and_observation_bus_must_agree() {
    assert_eq!(raw(READ).exchange_count, 1);
    let fixed = READ
        .replace(" 720#", " 18DA35F1#")
        .replace(" 728#", " 18DAF135#");
    assert_eq!(raw(&fixed).exchange_count, 1);
    for invalid in [
        READ.replace("hs0 728", "ms0 728"),
        READ.replace("728", "729"),
        READ.replace("720", "00000720").replace("728", "00000728"),
        READ.replace("720", "321").replace("728", "329"),
        READ.replace("720", "7DF").replace("728", "7E8"),
        fixed.replace("18DAF135", "18DAF136"),
        fixed.replace("18DA35F1", "18DB33F1"),
        fixed.replace("35", "FF"),
        fixed.replace("35", "F1"),
        fixed.replace("F1", "F2"),
    ] {
        no_match(&invalid);
    }
    // Same 11-bit candidate exists on both buses, but the reply is on the other one.
    no_match("(0.0) hs0 726#0322A123\n(0.1) ms0 72E#0462A123CD\n");
}

#[test]
fn single_frame_service_identifier_and_control_must_match() {
    for (request, response, control) in [
        ("0322A123", "0462A123CD", ""),
        ("042EA123CD", "036EA123", ""),
        ("052FA12303CD", "056FA12303CD", "03"),
        ("043101A123", "047101A123", "01"),
    ] {
        let input = format!("(0.0) hs0 720#{request}\n(0.2) hs0 728#{response}\n");
        let a = raw(&input);
        assert_eq!(a.exchange_count, 1, "{input}");
        assert_eq!(a.exchanges[0].control, control);
        no_match(&input.replace(response, &response.replace("A123", "A124")));
        no_match(&input.replace(response, "037F1931"));
    }
    for (request, response) in [
        ("0422A123", "0462A123CD"),
        ("0322A123", "0362A123"),
        ("0322A123", "036EA123"),
        ("032EA123", "036EA123"),
        ("042EA123CD", "046EA123CD"),
        ("052FA12303CD", "056FA12302CD"),
        ("043101A123", "047102A123"),
        ("043181A123", "047101A123"),
        ("0322A123", "037F2278"),
        ("0322A123", "047F223100"),
    ] {
        no_match(&format!(
            "(0.0) hs0 720#{request}\n(0.2) hs0 728#{response}\n"
        ));
    }
}

#[test]
fn segmentation_requires_opposite_flow_control_and_fresh_sequence() {
    let valid = "(0.0) hs0 720#0322A123\n(0.1) hs0 728#101162A123112233\n(0.2) hs0 720#300100\n(0.3) hs0 728#2144556677889900\n(0.4) hs0 720#300000\n(0.5) hs0 728#22AABBCCDD\n";
    assert_eq!(raw(valid).exchange_count, 1);
    for (from, to) in [
        ("(0.2) hs0 720#300100\n", ""),
        ("(0.4) hs0 720#300000\n", ""),
        ("720#300100", "728#300100"),
        ("hs0 720#300100", "ms0 720#300100"),
        ("300100", "320100"),
        ("300100", "3001"),
        ("300100", "300180"),
        ("214455", "224455"),
        ("22AABB", "21AABB"),
        ("22AABBCCDD", "22AABBCC"),
        ("(0.5)", "(1.41)"),
        ("101162", "100762"),
    ] {
        let invalid = valid.replace(from, to);
        assert_ne!(invalid, valid);
        no_match(&invalid);
    }
    for damaged in [
        CLIP.replacen(",300000\n", ",320000\n", 1),
        CLIP.replacen("21D4", "23D4", 1),
        CLIP.replacen("18DAF160,00000100,300000", "18DA60F1,00000100,300000", 1),
    ] {
        assert!(!raw(&damaged).exchanges.iter().any(|e| e.service == "2E"));
    }
}

#[test]
fn response_pending_is_bounded_and_needs_a_terminal_reply() {
    fn delayed(pending: &[f64], end: f64) -> String {
        let mut s = "(0.0) hs0 720#0322A123\n".to_owned();
        for t in pending {
            writeln!(s, "({t:.3}) hs0 728#037F2278").unwrap();
        }
        writeln!(s, "({end:.3}) hs0 728#0462A123CD").unwrap();
        s
    }
    let valid = delayed(&[1., 5., 9., 13.], 17.);
    let a = raw(&valid);
    assert_eq!(a.exchange_count, 1);
    assert_eq!(a.exchanges[0].pending, 4);
    for invalid in [
        delayed(&[], 2.001),
        delayed(&[2.001], 2.01),
        delayed(&[1.], 6.001),
        delayed(&[1., 2., 3., 4., 5.], 5.1),
        delayed(&[1.9, 6.8, 11.7, 16.6], 20.1),
        delayed(&[0.1], 0.2).replace("7F22", "7F2E"),
    ] {
        no_match(&invalid);
    }
}

#[test]
fn readback_compares_bytes_on_the_immediate_following_exchange_only() {
    const WRITE: &str = "(0.0) hs0 720#052EA123CDAB0000\n(0.1) hs0 728#036EA123\n";
    const CHECK: &str = "(0.3) hs0 720#0322A123\n(0.4) hs0 728#0562A123CDABFFFF\n";
    for (tail, expected) in [
        (CHECK.to_owned(), "Matched"),
        (CHECK.replace("CDAB", "CDAC"), "Different"),
        (CHECK.replace("0562", "0462"), "Different"),
        (CHECK.replace("A123", "A124"), ""),
        (CHECK.replace("0562A123CDABFFFF", "037F2231"), ""),
        (CHECK.replace("0.3", "6.3").replace("0.4", "6.4"), ""),
        (CHECK.replace("720", "7E0").replace("728", "7E8"), ""),
        (format!("(0.2) hs0 720#023E80\n{CHECK}"), ""),
        (format!("(0.2) hs0 123#00\n{CHECK}"), "Matched"),
        // A request with no final reply still breaks the link, even when
        // it has expired before the next request for the original DID.
        (
            "(0.2) hs0 720#0322A124\n(2.3) hs0 720#0322A123\n(2.4) hs0 728#0562A123CDAB\n".into(),
            "",
        ),
    ] {
        let a = raw(&format!("{WRITE}{tail}"));
        let first = &a.exchanges[0];
        assert_eq!(first.service, "2E");
        assert_eq!(first.readback, expected, "{tail}");
    }
    let denied = WRITE.replace("036EA123", "037F2E31");
    let a = raw(&format!("{denied}{CHECK}"));
    assert_eq!(a.exchange_count, 2);
    assert!(a.exchanges[0].readback.is_empty());
}

#[test]
fn overlap_is_ambiguous_on_one_route_and_independent_across_routes() {
    no_match("(0.0) hs0 720#0322A123\n(0.1) hs0 720#0322A123\n(0.2) hs0 728#0462A123CD\n");
    let a = raw(
        "(0.0) hs0 726#0322A123\n(0.1) ms0 726#0322A124\n(0.2) ms0 72E#0462A124CD\n(0.3) hs0 72E#0462A123CA\n",
    );
    assert_eq!(a.exchange_count, 2);
    assert_eq!(a.exchanges[0].bus, "hs0");
    assert_eq!(a.exchanges[0].identifier, "A123");
    assert_eq!(a.exchanges[1].bus, "ms0");
    assert_eq!(a.exchanges[1].identifier, "A124");
}

#[test]
fn summary_is_bounded_by_request_order_even_when_first_reply_arrives_last() {
    let mut log = "(0.0) hs0 720#0322A123\n".to_owned();
    for i in 1..=104 {
        writeln!(log, "(0.{i:03}0) hs0 7E0#0322B{i:03X}").unwrap();
        writeln!(log, "(0.{i:03}5) hs0 7E8#0462B{i:03X}AB").unwrap();
    }
    log.push_str("(0.5) hs0 728#0462A123CD\n");
    let a = raw(&log);
    assert_eq!(a.exchange_count, 105);
    assert_eq!(a.exchanges.len(), 100);
    assert_eq!(a.exchanges[0].identifier, "A123");
    assert_eq!(a.exchanges[99].identifier, "B063");
}

#[test]
fn keep_late_marked_operations_after_polling_in_both_summaries() {
    let mut rows = String::new();
    for i in 1..=140 {
        let t = i * 500;
        writeln!(rows, "{t},{t},hs0,720,00000000,0322A124").unwrap();
        writeln!(rows, "{0},{0},hs0,728,00000000,0462A124CD", t + 50).unwrap();
    }
    let long = CLIP.replacen("1000000,1000000,", &format!("{rows}1000000,1000000,"), 1);
    let a = raw(&long);
    assert_eq!(a.exchange_count, 143);
    for list in [
        a.exchanges.iter().collect::<Vec<_>>(),
        a.selected_exchanges(),
    ] {
        let end = &list[list.len() - 3..];
        assert_eq!(end[0].service, "2E");
        assert_eq!(end[0].readback, "Matched");
        assert_eq!(end[1].service, "22");
        assert_eq!(end[2].outcome, "Negative 31");
        assert!(end.iter().all(|r| r.marker == Some(1)));
    }
}

#[test]
fn wait_limits_and_sequence_wrap_apply_in_each_direction() {
    // A long read tests sequence F -> 0 and a non-padded last segment.
    let mut log = "(0.000) hs0 720#0322BEE0\n(0.010) hs0 728#107762BEE0010203\n".to_string();
    for i in 1..=3 {
        writeln!(log, "(0.01{i}) hs0 720#310000").unwrap();
    }
    log += "(0.020) hs0 720#300000\n";
    for i in 1..=16 {
        writeln!(log, "(0.{:03}) hs0 728#2{:X}01020304050607", 20 + i, i % 16).unwrap();
    }
    log += "(0.037) hs0 728#21AA\n";
    assert_eq!(raw(&log).exchange_count, 1);
    no_match(&log.replace("20010203", "21010203"));
    no_match(&log.replace("(0.020)", "(0.014) hs0 720#310000\n(0.020)"));
    no_match(&log.replace("1077", "1078"));
}

#[test]
fn a_long_poll_does_not_hide_a_marker_on_an_ordinary_read() {
    let mut text = String::from("host_us,adapter_us,bus,id,flags,data\n");
    for i in 0..130 {
        let t = i * 1000000;
        if i == 120 {
            writeln!(text, "{t},,mark,1,,").unwrap();
        }
        writeln!(text, "{t},{t},hs0,720,00000000,0322A123").unwrap();
        writeln!(text, "{0},{0},hs0,728,00000000,0462A12300", t + 500).unwrap();
    }
    text += "130000000,,end,elapsed,,\n";
    let a = raw(&text);
    assert_eq!(a.exchange_count, 130);
    let list = a.selected_exchanges();
    assert_eq!(list.len(), 20);
    assert!(list.iter().any(|e| e.marker_delta == Some(0.0)));
    assert!(list.windows(2).all(|p| p[0].started < p[1].started));
}

#[test]
#[ignore = "optional pinned TERRANZ 2010 file, not a 2008 vehicle test"]
fn heater_recording_excerpt() {
    use sha2::{Digest, Sha256};
    let text = std::fs::read_to_string(std::env::var("RR_2010_CSV").unwrap()).unwrap();
    assert_eq!(
        crate::gateway::hex(&Sha256::digest(text.as_bytes())).to_ascii_lowercase(),
        "f2e6a19bad5388784b5944c62cbec8af23e9f601d644ab6971a6e70ef041fd5d"
    );
    let full = inspect_log(text.clone(), true);
    assert_eq!(full.sequence_gaps, 45);
    assert_eq!(full.exchange_count, 0);
    // The CSV has no channel or identifier-width flags. For this test
    // only, map the monitor's documented pair to 11-bit MS. Do not assign
    // a width to other traffic. Check every intervening logger sequence.
    let mut log = String::new();
    let mut next = 153670;
    for line in text.lines().skip(1) {
        let c: Vec<_> = line.split(',').collect();
        let seq = c[1].parse::<u32>().unwrap();
        if !(153670..=163812).contains(&seq) {
            continue;
        }
        assert_eq!((c[0], seq), ("0", next));
        next += 1;
        if matches!(c[3], "00000733" | "0000073B") {
            assert_eq!(c[4], "8");
            let t = c[2].parse::<u32>().unwrap();
            writeln!(
                log,
                "({}.{:03}) ms0 {}#{}",
                t / 1000,
                t % 1000,
                &c[3][5..],
                c[5]
            )
            .unwrap();
        }
    }
    assert_eq!(next, 163813);
    let sample = raw(&log);
    assert_eq!(sample.packets.len(), 200);
    assert!(
        sample
            .exchanges
            .iter()
            .all(|e| e.service == "22" && e.outcome == "Positive" && e.readback.is_empty())
    );
    let counts = ["982F", "9831", "9A06"].map(|id| {
        sample
            .exchanges
            .iter()
            .filter(|e| e.identifier == id)
            .count()
    });
    eprintln!("Matched heater pairs by identifier {counts:?}");
    assert_eq!(counts, [20, 24, 28]);
    assert_eq!(sample.exchange_count, 72);
    no_match(&log.replace("ms0", "hs0"));
}
