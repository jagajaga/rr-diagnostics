//! Synthetic CAN conversations. Each expected diagnostic request is written
//! independently of the production route planner and ISO-TP encoder.
use super::*;
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Route(u16, u32, u32, &'static str);
const PCM: Route = Route(CAN, 0x18da10f1, 0x18daf110, "hs0 18DAF110");
const ROUTES: [Route; 4] = [
    PCM,
    Route(MS, 0x18da80f1, 0x18daf180, "ms0 18DAF180"),
    Route(CAN, 0x7e0, 0x7e8, "hs0 7E8"),
    Route(MS, 0x727, 0x72f, "ms0 72F"),
];

struct Peer {
    fake: Fake,
    route: Route,
    control: Arc<SurveyControl>,
    // ISO-TP continuation frames are delivered only after a valid CTS.
    pending: Vec<Vec<u8>>,
    services: Vec<u8>,
    records: Vec<u8>,
}

impl Peer {
    fn response(&mut self, data: &[u8]) -> Vec<u8> {
        let fault = self.fake.fault;
        match data {
            [3, 0x19, 2, 0xaf, 0, 0, 0, 0] => {
                self.services.push(2);
                match fault {
                    "duplicate fault" => hex("5902af132b2209132b2208"),
                    "four records" => hex("5902af132b2309132b2209"),
                    "suffix changed" => hex("5902af132b2309"),
                    "no faults" => hex("5902af"),
                    "stop after faults" => {
                        self.control.stop();
                        hex("5902af132b2209")
                    }
                    _ => hex("5902af132b2209"),
                }
            }
            [2, 0x19, 3, 0, 0, 0, 0, 0] => {
                self.services.push(3);
                match fault {
                    "empty" => hex("5903"),
                    "other code" => hex("5903132b2301"),
                    "negative index" => hex("7f1931"),
                    "malformed index" => hex("5903132b22"),
                    "duplicate" => hex("5903132b2201132b2201"),
                    "wildcard" => hex("5903132b22ff"),
                    "four records" => hex("5903132b2201132b2202132b2203132b2204"),
                    "too many" => hex("5903132b2201132b2202132b2203132b2204132b2205"),
                    // The middle entry has the same base DTC, different suffix.
                    _ => hex("5903132b2203132b2302132b2201"),
                }
            }
            [6, 0x19, 4, 0x13, 0x2b, 0x22, record, 0] => {
                self.services.push(4);
                self.records.push(*record);
                let mut reply = hex("5904132b2209000205040064050500c8");
                reply[6] = *record;
                match fault {
                    "wrong code" => reply[4] ^= 1,
                    "wrong record" => reply[6] ^= 1,
                    "zero identifiers" => reply[7] = 0,
                    "negative record" => return hex("7f1931"),
                    "negative second" if self.records.len() == 2 => return hex("7f1922"),
                    _ => {}
                }
                reply
            }
            _ => panic!("Unexpected diagnostic request {data:02x?}"),
        }
    }
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let Route(node, tx, rx, _) = self.route;
        let fault = self.fake.fault;
        if word(b, 8) != 8 {
            if word(b, 8) == 12 && self.services.last() == Some(&3) && fault == "stop at power" {
                self.control.stop();
            }
            return self.fake.send(b);
        }
        assert_eq!(word(b, 4), node);
        assert_eq!(long(b, 16), if tx > 0x7ff { 256 } else { 0 });
        assert_eq!(long(b, 24), 12);
        assert_eq!(b[28..32], tx.to_be_bytes());
        assert_eq!(self.fake.id, rx);
        if self.fake.stage < 2 {
            self.fake.send(b)?;
            if fault == "different vehicle" {
                self.fake.vin[16] = b'7';
            }
            return Ok(());
        }
        self.fake.ops.push(8);
        self.fake.reads.push(b[32..].to_vec());
        let mut ack = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
        let mut done = hex("1400f251000001050a000b0001000000060100001c0a5c00");
        for msg in [&mut ack, &mut done] {
            msg[6..8].copy_from_slice(&node.to_le_bytes());
            msg[10..12].copy_from_slice(&b[10..12]);
        }
        if fault == "missing confirmation" && b[32..] == hex("0219030000000000") {
            done.clear();
        }
        ack.extend(done);
        let mut frames = vec![];
        if !self.pending.is_empty() {
            assert_eq!(b[32..], hex("3000000000000000"));
            frames.append(&mut self.pending);
            if self.services.last() == Some(&3) {
                match fault {
                    "stop after index" => self.control.stop(),
                    "power after index" => self.fake.power_lost = true,
                    _ => {}
                }
            }
        } else {
            assert!(self.services.len() < 6, "Unexpected retry");
            let reply = self.response(&b[32..]);
            if self.services.last() == Some(&4) && fault == "pending" {
                frames.push(hex("037f1978"));
            }
            if reply.len() <= 7 {
                let mut frame = vec![reply.len() as u8];
                frame.extend(reply);
                frames.push(frame);
                if fault == "extra response" {
                    frames.push(hex("035902af"));
                }
            } else {
                let mut first = vec![0x10, reply.len() as u8];
                first.extend(&reply[..6]);
                frames.push(first);
                for (i, bytes) in reply[6..].chunks(7).enumerate() {
                    let mut frame = vec![0x21 + i as u8];
                    frame.extend(bytes);
                    self.pending.push(frame);
                }
            }
        }
        for (i, frame) in frames.iter().enumerate() {
            let mut msg = Fake::incoming(node, rx, frame);
            let stamp = 10_000_000 + 10_000 * self.fake.reads.len() as u32 + i as u32;
            msg[20..24].copy_from_slice(&stamp.to_le_bytes());
            ack.extend(msg);
        }
        self.fake.queue.extend(ack.chunks(13).map(|p| p.to_vec()));
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

fn run(route: Route, fault: &'static str) -> (String, String, Peer) {
    let source = route.3;
    let vin = if route.1 > 0x7ff {
        "4C4D414D373338"
    } else {
        "4D463145343041"
    };
    let reference = format!(
        "(0.0) {source}#101462F19053414C\n(0.1) {source}#21{vin}\n(0.2) {source}#2241313233343536\n(0.3) {source}#075902AF132B2209\n"
    );
    let request = snapshot::plan_read(&reference, source, "P132B-22").unwrap();
    let control = Arc::new(SurveyControl::default());
    let mut peer = Peer {
        route,
        fake: Fake {
            fault,
            stop_after_vin: (fault == "stop after vin").then(|| control.clone()),
            ..Default::default()
        },
        control: control.clone(),
        pending: vec![],
        services: vec![],
        records: vec![],
    };
    let (note, log) = exchange(&mut peer, Mode::Snapshot(request, control));
    assert_eq!(peer.fake.ops.iter().filter(|n| **n == 13).count(), 1);
    assert_eq!(peer.fake.ops.iter().filter(|n| **n == 14).count(), 1);
    assert!(peer.fake.ops.ends_with(&[7, 5]), "{fault} {note}");
    (note, log, peer)
}

#[test]
fn stored_records_follow_the_index_on_both_buses_and_widths() {
    for route in ROUTES {
        let (note, log, peer) = run(route, "pending");
        assert!(!note.contains("Incomplete"), "{note}");
        assert_eq!(peer.services, [2, 3, 4, 4]);
        assert_eq!(peer.records, [3, 1]);
        let a = crate::analyze(log);
        assert_eq!(a.faults.len(), 1);
        assert!(a.samples.is_empty() && a.damaged == 0 && a.skipped == 0);
        assert_eq!(a.freeze_frames.len(), 2);
        for (frame, record) in a.freeze_frames.iter().zip([3, 1]) {
            assert_eq!(frame.source, route.3);
            assert_eq!(frame.code, "P132B-22");
            assert_eq!((frame.status, frame.record, frame.count), (9, record, 2));
            assert_eq!(frame.data, hex("05040064050500c8"));
        }
    }
}

#[test]
fn four_distinct_records_for_exactly_one_matching_fault() {
    let (note, log, peer) = run(PCM, "four records");
    assert!(!note.contains("Incomplete"), "{note}");
    assert_eq!(peer.services, [2, 3, 4, 4, 4, 4]);
    assert_eq!(peer.records, [1, 2, 3, 4]);
    let a = crate::analyze(log);
    assert_eq!(a.faults.len(), 2);
    assert_eq!(a.freeze_frames.len(), 4);
}

#[test]
fn no_matching_record_is_a_normal_result() {
    for fault in ["empty", "other code"] {
        let (note, log, peer) = run(PCM, fault);
        assert!(!note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.services, [2, 3]);
        assert!(crate::analyze(log).freeze_frames.is_empty());
    }
}

#[test]
fn stop_on_identity_fault_or_record_index_conflicts() {
    for (fault, sent) in [
        ("different vehicle", 0),
        ("stop after vin", 0),
        ("suffix changed", 1),
        ("duplicate fault", 1),
        ("no faults", 1),
        ("stop after faults", 1),
        ("extra response", 1),
        ("stop at power", 2),
        ("missing confirmation", 2),
        ("negative index", 2),
        ("malformed index", 2),
        ("duplicate", 2),
        ("wildcard", 2),
        ("too many", 2),
        ("stop after index", 2),
        ("power after index", 2),
    ] {
        let (note, _, peer) = run(PCM, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.services.len(), sent, "{fault} {note}");
        assert!(peer.records.is_empty(), "{fault} {note}");
    }
}

#[test]
fn bad_record_aborts_without_retry_and_keeps_received_data() {
    for fault in [
        "wrong code",
        "wrong record",
        "zero identifiers",
        "negative record",
    ] {
        let (note, _, peer) = run(PCM, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.records, [3], "{fault} {note}");
    }
    let (note, log, peer) = run(PCM, "negative second");
    assert!(note.contains("Incomplete"), "{note}");
    assert_eq!(peer.records, [3, 1]);
    let a = crate::analyze(log);
    assert_eq!(a.freeze_frames.len(), 1);
    assert_eq!(a.freeze_frames[0].record, 3);
}
