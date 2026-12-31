//! Synthetic SDD fields, CAN replies, times and VINs only. No adapter access.
use super::*;
use std::sync::Arc;

struct Peer {
    fake: Fake,
    control: Arc<MonitorControl>,
    extended: bool,
    expected: Vec<u16>,
    polls: usize,
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let op = word(b, 8);
        let fault = self.fake.fault;
        if op != 8 {
            if op == 12 && self.fake.stage == 2 && fault == "stop at power" {
                self.control.stop();
            }
            return self.fake.send(b);
        }

        // Check the physical route on *every* transmission, including VIN
        // and ISO-TP flow control. Reject any other service or identifier.
        let (tx, rx): (u32, u32) = if self.extended {
            (0x18da10f1, 0x18daf110)
        } else {
            (0x7e0, 0x7e8)
        };
        assert_eq!(word(b, 4), CAN);
        assert_eq!(long(b, 16), if self.extended { 0x100 } else { 0 });
        assert_eq!(long(b, 24), 12);
        assert_eq!(b[28..32], tx.to_be_bytes());
        assert_eq!(self.fake.id, rx);
        match self.fake.stage {
            0 => {
                assert!(self.fake.reads.is_empty());
                assert_eq!(b[32..], hex("0322f19000000000"));
                self.fake.send(b)?;
                if matches!(fault, "wrong engine" | "pcm padded wrong engine") {
                    // Same car family and year, engine 5 = 4.4 V8 AJ.
                    self.fake.vin[7] = b'5';
                }
                return Ok(());
            }
            1 => {
                assert_eq!(b[32..], hex("3000000000000000"));
                self.fake.send(b)?;
                if fault == "stop after vin" {
                    self.control.stop();
                }
                return Ok(());
            }
            2 => {}
            _ => panic!("Unexpected request {b:02X?}"),
        }
        let did = self.expected[self.polls % self.expected.len()];
        let [a, z] = did.to_be_bytes();
        assert_eq!(b[32..], [3, 0x22, a, z, 0, 0, 0, 0]);
        self.fake.ops.push(op);
        self.fake.reads.push(b[32..].to_vec());
        self.polls += 1;
        assert!(self.polls <= 30, "poll limit exceeded");
        let mut ack = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
        let mut done = hex("1400f251000001050a000b0001000000060100001c0a5c00");
        ack[10..12].copy_from_slice(&b[10..12]);
        done[10..12].copy_from_slice(&b[10..12]);
        match fault {
            "missing confirmation" => done.clear(),
            "stale confirmation" => done[10] = 0,
            "error status" => done[16] = 5,
            "stop in flight" => self.control.stop(),
            "power after first" => self.fake.power_lost = true,
            _ => {}
        }
        ack.extend(done);
        let [hi, lo] = (300 + 10 * self.polls as u16).to_be_bytes();
        let data = match fault {
            "wrong did" => vec![5, 0x62, 5, 5, hi, lo],
            "negative did" => vec![3, 0x7f, 0x22, 0x31],
            "short" => vec![4, 0x62, 5, 4, hi],
            "long" => vec![6, 0x62, 5, 4, hi, lo, 0],
            "multi" => vec![0x10, 8, 0x62, 5, 4, hi, lo, 0],
            "bad second" if self.polls == 2 => vec![3, 0x7f, 0x22, 0x22],
            "stale second" if self.polls == 2 => vec![5, 0x62, 5, 4, hi, lo],
            "short second" if self.polls == 2 => vec![4, 0x62, a, z, hi],
            _ if did == 0x1294 => vec![4, 0x62, a, z, self.polls as u8],
            _ if did == 0xdd01 => vec![6, 0x62, a, z, 1, hi, lo],
            _ => vec![5, 0x62, a, z, hi, lo],
        };
        let id = if fault == "wrong node" { rx + 1 } else { rx };
        let mut frame = Fake::incoming(CAN, id, &data);
        let us = 10_000_000
            + if fault == "frozen time" {
                0
            } else {
                self.polls as u32 * 250_000
            };
        frame[20..24].copy_from_slice(&us.to_le_bytes());
        if fault != "no data" {
            ack.extend(&frame);
        }
        if fault == "duplicate" {
            ack.extend(frame);
        }
        self.fake.queue.extend(ack.chunks(13).map(|p| p.to_vec()));
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

fn run(year: u16, engine: &str, key: u32, fault: &'static str) -> (String, String, Peer) {
    run_group(
        crate::sdd::test_monitor_library(),
        year,
        engine,
        &[key],
        &[0x0504],
        fault,
    )
}

fn run_group(
    db: Arc<crate::Sdd>,
    year: u16,
    engine: &str,
    keys: &[u32],
    expected: &[u16],
    fault: &'static str,
) -> (String, String, Peer) {
    let control = Arc::new(MonitorControl::default());
    if fault == "already stopped" {
        control.stop();
    }
    let mut peer = Peer {
        fake: Fake {
            fault,
            ..Default::default()
        },
        control: control.clone(),
        extended: year < 2010,
        expected: expected.to_vec(),
        polls: 0,
    };
    let mode = Mode::Measurement(db, year, engine.into(), keys.to_vec(), control);
    let (note, log) = exchange(&mut peer, mode);
    assert_eq!(
        peer.fake.ops.iter().filter(|n| **n == 13).count(),
        peer.fake.ops.iter().filter(|n| **n == 14).count(),
        "{fault} {note}"
    );
    if peer.fake.ops.contains(&6) {
        assert!(peer.fake.ops.ends_with(&[7, 5]), "{fault} {note}");
    }
    (note, log, peer)
}

#[test]
fn selected_did_only_on_both_pcm_address_formats() {
    for (year, engine, key, source) in [
        (2008, "3.6 TDV8", 0, "hs0 18DAF110"),
        (2010, "5.0 V8 SC", 1, "hs0 7E8"),
    ] {
        let (note, log, peer) = run(year, engine, key, "");
        assert!(!note.contains("Incomplete"), "{note}");
        assert_eq!(peer.polls, 30);
        let samples = peer.control.drain();
        assert_eq!(samples.len(), 30);
        assert!(peer.control.drain().is_empty());
        let saved = crate::analyze(log);
        assert_eq!(saved.vins.len(), 1);
        assert_eq!(saved.packets.len(), 31);
        assert!(saved.faults.is_empty() && saved.damaged == 0);
        for (i, sample) in samples.iter().enumerate() {
            assert_eq!(sample.source, source);
            assert!(sample.signal.contains("0504"));
            assert!((sample.value - (31 + i) as f64).abs() < 1e-8);
            let packet = &saved.packets[i + 1];
            assert_eq!(packet.source, source);
            assert!(packet.bytes.starts_with(&[0x62, 5, 4]));
            assert_eq!(packet.time, 10.25 + 0.25 * i as f64);
        }
    }
}

#[test]
fn pcm_padded_vin_before_airflow_measurements() {
    for fault in [
        "pcm padded",
        "pcm padded bad tail",
        "pcm padded wrong engine",
    ] {
        let (note, log, peer) = run_group(
            crate::Sdd::test_group_library(),
            2008,
            "3.6 TDV8",
            &[0, 2],
            &[0x0504, 0x0505],
            fault,
        );
        if fault == "pcm padded" {
            assert!(!note.contains("Incomplete"), "{note}");
            assert_eq!(peer.polls, 30);
            assert!(log.contains("18DAF110#2300000000000000"));
            let a = crate::analyze(log);
            assert_eq!((a.padded_vins, a.vins.len(), a.packets.len()), (1, 1, 31));
            assert_eq!(peer.control.drain().len(), 30);
        } else {
            assert!(note.contains("Incomplete"), "{note}");
            assert_eq!(peer.polls, 0);
            assert!(peer.control.drain().is_empty());
        }
    }
    for (year, engine, key) in [(2009, "3.6 TDV8", 0), (2010, "5.0 V8 SC", 1)] {
        let (note, _, peer) = run(year, engine, key, "pcm padded");
        assert!(note.contains("Incomplete"), "{note}");
        assert_eq!(peer.polls, 0);
        assert_eq!(peer.fake.reads.len(), 1);
    }
}

#[test]
fn invalid_selection_or_stopped_control_never_transmits() {
    for (year, engine, key, fault) in [
        (2008, "3.6 TDV8", 1, ""),
        (2010, "5.0 V8 SC", 0, ""),
        (2008, "4.4 V8 AJ", 0, ""),
        (2008, "3.6 TDV8", u32::MAX, ""),
        (2008, "3.6 TDV8", 0, "already stopped"),
    ] {
        let (note, log, peer) = run(year, engine, key, fault);
        assert!(note.contains("Incomplete") && log.is_empty(), "{note}");
        assert!(peer.fake.reads.is_empty());
    }
}

#[test]
fn requires_matching_vin_power_and_no_stop_before_polling() {
    for fault in [
        "silent",
        "negative",
        "other",
        "wrong engine",
        "sequence",
        "power loss",
        "stop after vin",
        "stop at power",
    ] {
        let (note, _, peer) = run(2008, "3.6 TDV8", 0, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.polls, 0, "{fault} {note}");
        assert!(peer.control.drain().is_empty());
    }
    let (note, _, peer) = run(2009, "3.6 TDV8", 0, "");
    assert!(note.contains("Incomplete") && peer.polls == 0);
}

#[test]
fn reject_bad_read_before_reporting_a_value_or_retrying() {
    for fault in [
        "wrong did",
        "negative did",
        "short",
        "long",
        "multi",
        "wrong node",
        "no data",
        "duplicate",
        "missing confirmation",
        "stale confirmation",
        "error status",
    ] {
        let (note, _, peer) = run(2008, "3.6 TDV8", 0, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.polls, 1, "{fault} {note}");
        assert!(peer.control.drain().is_empty(), "{fault} {note}");
    }
}

#[test]
fn abort_ends_polling_without_losing_earlier_evidence() {
    for (fault, count) in [
        ("stop in flight", 1),
        ("power after first", 1),
        ("bad second", 2),
        ("frozen time", 2),
    ] {
        let (note, log, peer) = run(2008, "3.6 TDV8", 0, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.polls, count, "{fault} {note}");
        assert!(log.contains("18DAF110#056205040136"));
        let samples = peer.control.drain();
        assert!(samples.len() <= 1);
        if fault == "bad second" {
            assert_eq!(samples.len(), 1);
            assert_eq!(samples[0].value, 31.);
        }
    }
}

#[test]
fn interleave_in_requested_order_and_finish_whole_rounds() {
    let db = crate::Sdd::test_group_library();
    // Deliberately neither catalogue order nor identifier order.
    let keys = [2, 0, 7, 6, 3, 4];
    let ids = [0x0505, 0x0504, 0xdd01, 0x1294, 0x1412, 0xf41f];
    for n in 1..=6 {
        let (note, log, peer) = run_group(db.clone(), 2008, "3.6 TDV8", &keys[..n], &ids[..n], "");
        assert!(!note.contains("Incomplete"), "{n} · {note}");
        let total = 30 / n * n;
        assert_eq!(peer.polls, total);
        // Only a VIN, its flow-control frame and the approved reads.
        assert_eq!(peer.fake.reads.len(), total + 2);
        let saved = crate::analyze(log);
        assert_eq!(saved.packets.len(), total + 1);
        let samples = peer.control.drain();
        assert_eq!(samples.len(), total);
        for (i, sample) in samples.iter().enumerate() {
            let did = ids[i % n];
            let raw = match did {
                0x1294 => i + 1,
                0xdd01 => 65536 + 310 + 10 * i,
                _ => 310 + 10 * i,
            };
            assert!(sample.signal.starts_with(&format!("PCM {did:04X} ")));
            assert!((sample.value - raw as f64 * 0.1).abs() < 1e-8);
            assert_eq!(sample.source, "hs0 18DAF110");
            assert_eq!(sample.time, 10.25 + 0.25 * i as f64);
            let packet = &saved.packets[i + 1];
            assert_eq!(packet.time, sample.time);
            assert_eq!(packet.bytes[1..3], did.to_be_bytes());
        }
    }
}

#[test]
fn reject_invalid_groups_before_opening_a_can_channel() {
    let db = crate::Sdd::test_group_library();
    for keys in [
        vec![],
        vec![0, 2, 0],
        vec![0, 2, 3, 4, 5, 6, 7],
        vec![0, 1], // different year and engine
        vec![0, 8], // different module on HS
        vec![0, 9], // different module on MS
        vec![0, u32::MAX],
    ] {
        let (note, log, peer) = run_group(db.clone(), 2008, "3.6 TDV8", &keys, &[], "");
        assert!(
            note.contains("Incomplete") && log.is_empty(),
            "{keys:?} · {note}"
        );
        assert!(!peer.fake.ops.contains(&6));
        assert!(peer.fake.reads.is_empty());
        assert!(peer.control.drain().is_empty());
    }
}

#[test]
fn stop_the_whole_group_at_first_error() {
    for (fault, count) in [
        ("wrong engine", 0),
        ("stop after vin", 0),
        ("stop in flight", 1),
        ("power after first", 1),
        ("bad second", 2),
        ("stale second", 2),
        ("short second", 2),
        ("frozen time", 2),
    ] {
        let (note, _, peer) = run_group(
            crate::Sdd::test_group_library(),
            2008,
            "3.6 TDV8",
            &[0, 2, 3],
            &[0x0504, 0x0505, 0x1412],
            fault,
        );
        assert!(note.contains("Incomplete"), "{fault} · {note}");
        assert_eq!(peer.polls, count, "{fault} · {note}");
        let samples = peer.control.drain();
        if count == 2 {
            assert_eq!(samples.len(), 1);
            assert!(samples[0].signal.starts_with("PCM 0504 "));
            assert_eq!(samples[0].value, 31.);
        } else {
            assert!(samples.len() <= count);
        }
    }
}

#[test]
#[ignore = "requires the private SDD 169 index"]
fn interleave_factory_tdv8_airflow_banks() {
    let db = Arc::new(crate::Sdd::open(
        std::env::var("RR_SDD_TEST_INDEX").unwrap(),
    ));
    assert!(db.problem().is_empty());
    let options = db.monitor_options(2008, "3.6 TDV8".into());
    let keys = ["0504", "0505"].map(|id| {
        options
            .iter()
            .find(|o| o.module == "PCM" && o.identifier == id)
            .unwrap()
            .key
    });
    for fault in ["", "pcm padded"] {
        let (note, _, peer) = run_group(
            db.clone(),
            2008,
            "3.6 TDV8",
            &keys,
            &[0x0504, 0x0505],
            fault,
        );
        assert!(!note.contains("Incomplete"), "{note}");
        let samples = peer.control.drain();
        assert_eq!(samples.len(), 30);
        for (i, s) in samples.iter().enumerate() {
            let id = ["0504", "0505"][i % 2];
            assert!(s.signal.starts_with(&format!("PCM {id} ")));
            assert!(s.signal.ends_with("kg/h"));
            assert!((s.value - (310 + 10 * i) as f64 * 0.36).abs() < 1e-8);
            assert_eq!(s.time, 10.25 + 0.25 * i as f64);
        }
    }
}

// Exercise every eligible route and payload size with the private index.
// These identifiers come from that index. All vehicle replies are generated.
struct CataloguePeer {
    fake: Fake,
    node: u16,
    request: u32,
    response: u32,
    vin: String,
    identifier: Vec<u8>,
    size: usize,
    polls: usize,
}
impl Pipe for CataloguePeer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        if word(b, 8) != 8 {
            return self.fake.send(b);
        }
        assert_eq!(word(b, 4), self.node);
        assert_eq!(&b[28..32], &self.request.to_be_bytes());
        assert_eq!(long(b, 16), if self.request > 0x7ff { 256 } else { 0 });
        assert_eq!(self.fake.id, self.response);
        if self.fake.stage < 2 {
            self.fake.send(b)?;
            self.fake.vin = self.vin.as_bytes().to_vec();
            return Ok(());
        }
        let mut expected = vec![3, 0x22];
        expected.extend(&self.identifier);
        expected.resize(8, 0);
        assert_eq!(&b[32..], expected);
        self.polls += 1;
        assert!(self.polls <= 30);
        let mut ack = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
        let mut done = hex("1400f251000001050a000b0001000000060100001c0a5c00");
        for msg in [&mut ack, &mut done] {
            msg[6..8].copy_from_slice(&self.node.to_le_bytes());
            msg[10..12].copy_from_slice(&b[10..12]);
        }
        let mut data = vec![3 + self.size as u8, 0x62];
        data.extend(&self.identifier);
        data.resize(4 + self.size, self.polls as u8);
        let mut reply = Fake::incoming(self.node, self.response, &data);
        reply[20..24].copy_from_slice(&(10_000_000 + self.polls as u32 * 300_000).to_le_bytes());
        ack.extend(done);
        ack.extend(reply);
        self.fake.queue.push_back(ack);
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(t)
    }
}

#[test]
#[ignore = "requires the private SDD 169 index"]
fn all_catalogue_monitor_routes() {
    let db = Arc::new(crate::Sdd::open(
        std::env::var("RR_SDD_TEST_INDEX").unwrap(),
    ));
    assert!(db.problem().is_empty());
    let mut total = 0;
    let mut channels = 0;
    let mut named = std::collections::BTreeMap::new();
    for p in crate::profiles().into_iter().filter(|p| p.year >= 2007) {
        let engine = match p.engine.as_str() {
            "3.6 TDV8" => "7",
            "4.4 TDV8" => "J",
            "4.4 V8 AJ" => "5",
            "4.2 V8 SC" => "3",
            "5.0 V8" => "D",
            "5.0 V8 SC" => "E",
            _ => panic!(),
        };
        let year = b"789ABC"[(p.year - 2007) as usize] as char;
        let vin = format!("SALLMAM{engine}3{year}A123456");
        assert_eq!(crate::identify(vin.clone()).unwrap().engine, p.engine);
        let fields = db.qualified_fields(p.year, &p.engine);
        let routes = crate::survey_routes(p.year);
        for opt in db.monitor_options(p.year, p.engine.clone()) {
            let route = routes.iter().find(|r| r.module == opt.module).unwrap();
            let (bus, id) = route.source.split_once(' ').unwrap();
            let field = fields.iter().find(|m| m.key == opt.key).unwrap();
            let mut peer = CataloguePeer {
                fake: Fake::default(),
                node: if bus == "hs0" { CAN } else { MS },
                request: u32::from_str_radix(&route.request_id, 16).unwrap(),
                response: u32::from_str_radix(id, 16).unwrap(),
                vin: vin.clone(),
                identifier: hex(&field.identifier),
                size: field.length as usize,
                polls: 0,
            };
            let control = Arc::new(MonitorControl::default());
            let mode = Mode::Measurement(
                db.clone(),
                p.year,
                p.engine.clone(),
                vec![opt.key],
                control.clone(),
            );
            let (note, log) = exchange(&mut peer, mode);
            assert!(
                !note.contains("Incomplete"),
                "{} {} · {note}",
                opt.module,
                opt.identifier
            );
            assert_eq!(peer.polls, 30);
            let fresh = control.drain();
            assert!(fresh.len() >= 30 && fresh.len() % 30 == 0);
            let recording = crate::annotate_scan(log, note, "measurement".into(), p.year);
            assert!(db.matches_measurement(
                p.year,
                p.engine.clone(),
                vec![opt.key],
                recording.clone()
            ));
            if opt.raw_count {
                let step = if field.length == 1 { 1 } else { 257 };
                for (i, sample) in fresh.iter().enumerate() {
                    assert!(sample.signal.contains("raw count"));
                    assert_eq!(sample.value, ((i + 1) * step) as f64);
                }
            }
            if p.year == 2008 && p.engine == "3.6 TDV8" {
                for sample in &fresh {
                    if sample.state.is_some() {
                        named
                            .entry(opt.module.clone())
                            .or_insert_with(std::collections::BTreeSet::new)
                            .insert(sample.signal.clone());
                    }
                }
            }
            let replay = db.reopen_measurement(recording);
            assert_eq!(fresh.len(), replay.samples.len());
            for (a, b) in fresh.iter().zip(replay.samples) {
                assert_eq!(
                    (a.time, a.value, &a.source, &a.signal, &a.state),
                    (b.time, b.value, &b.source, &b.signal, &b.state)
                );
            }
            total += 1;
            channels += fresh.len();
        }
    }
    println!(
        "{total} profile and route choices · {} polls · {channels} samples",
        total * 30
    );
    assert_eq!(named.len(), 9);
    assert_eq!(named.values().map(|s| s.len()).sum::<usize>(), 25);
    assert_eq!(total, 3 * (30 + 43 + 44) + 27 + 2 * 32 + 3 * (35 + 36));
    assert_eq!(
        channels,
        30 * (3 * (45 + 62 + 63) + 40 + 2 * 45 + 3 * (54 + 55))
    );
}

#[test]
fn unique_states_follow_a_sample_through_live_replay_and_snapshot() {
    let db = crate::Sdd::test_state_library();
    let (note, log, peer) = run_group(db.clone(), 2008, "3.6 TDV8", &[0], &[0x0504], "");
    let tagged = crate::annotate_scan(log, note, "measurement".into(), 2008);
    let live = peer.control.drain();
    let replay = db.reopen_measurement(tagged.clone()).samples;
    assert_eq!(live.len(), 30);
    assert_eq!(replay.len(), 30);
    for (i, (a, b)) in live.iter().zip(replay).enumerate() {
        let label = match i {
            0 => Some("First"),
            1 => Some("Second"),
            _ => None,
        };
        assert_eq!(a.state.as_deref(), label);
        assert_eq!((a.time, a.value, &a.state), (b.time, b.value, &b.state));
        let json = serde_json::to_value(a).unwrap();
        assert_eq!(json.get("state").is_some(), label.is_some());
        assert_eq!(json["state"].as_str(), label);
    }
    let frame = crate::FreezeFrame {
        source: live[0].source.clone(),
        code: "P0000-00".into(),
        time: 1.,
        status: 9,
        record: 1,
        count: 1,
        data: vec![5, 4, 1, 54],
    };
    let stored = db.freeze_values("SALLMAM738A123456".into(), frame);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].state.as_deref(), Some("First"));
    assert_eq!(stored[0].value, 31.);
    assert!(
        db.reopen_measurement(tagged.replace("hs0", "ms0"))
            .samples
            .is_empty()
    );
}

#[test]
#[ignore = "requires the private SDD 169 index"]
fn tdv8_states_are_bound_to_identifiers_and_bits() {
    let db = crate::Sdd::open(std::env::var("RR_SDD_TEST_INDEX").unwrap());
    assert!(db.problem().is_empty());
    let log = include_str!("../../../tests/fixtures/switches.log");
    let a = db.reopen_measurement(log.into());
    assert_eq!(a.samples.len(), 49);
    for (group, bits) in
        a.samples
            .chunks_exact(7)
            .zip([(0, 0), (1, 0), (3, 0), (0, 1), (8, 1), (9, 1), (1, 0)])
    {
        for (i, bit) in [0, 1, 3, 4, 5, 6, 8].into_iter().enumerate() {
            let code = if bit == 8 {
                bits.1
            } else {
                (bits.0 >> bit) & 1
            };
            let label = if bit == 1 {
                None
            } else if code == 1 {
                Some("Active")
            } else {
                Some("Inactive")
            };
            assert_eq!(group[i].value, f64::from(code));
            assert_eq!(group[i].state.as_deref(), label);
        }
    }
    let snapshot = |id: u16, data: &[u8], source: &str| {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.extend(data);
        db.freeze_values(
            "SALLMAM738A123456".into(),
            crate::FreezeFrame {
                source: source.into(),
                code: "P0000-00".into(),
                time: 0.1,
                status: 9,
                record: 1,
                count: 1,
                data: bytes,
            },
        )
    };
    for (v, code) in [(0x66, 3.), (0xc6, 6.), (0x86, 4.)] {
        let sample = snapshot(0xdd06, &[v], "hs0 18DAF11C");
        assert_eq!(sample.len(), 2);
        assert_eq!(sample[0].value, 6.);
        assert_eq!(sample[0].state.as_deref(), Some("Ignition on"));
        assert_eq!(sample[1].value, code);
        assert_eq!(
            sample[1].state.as_deref(),
            Some(if code == 4. {
                "Invalid"
            } else {
                "Power mode OK."
            })
        );
    }
    for (v, states) in [(1, ["Yes", "No"]), (2, ["No", "Yes"])] {
        let sample = snapshot(0xdd03, &[v], "hs0 18DAF110");
        assert_eq!(
            sample
                .iter()
                .map(|r| r.state.as_deref().unwrap())
                .collect::<Vec<_>>(),
            states
        );
    }
    assert!(snapshot(0x128d, &[0x7b, 1], "hs0 18DAF11C").is_empty());
}
