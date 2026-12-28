//! Synthetic CAN conversations only. The peer checks the route and sequence
//! against its own constants, independently of the driver's request builder.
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
const IDS: [u8; 6] = [0x11, 0x91, 0x12, 0x13, 0x88, 0x24];

struct Peer {
    fake: Fake,
    route: Route,
    control: Arc<SurveyControl>,
    pending: Vec<Vec<u8>>,
    sent: Vec<u8>,
}

impl Peer {
    fn frames(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let fault = self.fake.fault;
        if !self.pending.is_empty() {
            assert_eq!(data, hex("3000000000000000"));
            match fault {
                "power after first" => self.fake.power_lost = true,
                "stop after first" => self.control.stop(),
                "broken sequence" => self.pending[0][0] = 0x22,
                "truncated" => {
                    self.pending.pop();
                }
                "extra" => self.pending.push(hex("037f2231")),
                _ => {}
            }
            return std::mem::take(&mut self.pending);
        }

        let id = IDS[self.sent.len()]; // A seventh read is always an error.
        assert_eq!(data, [3, 0x22, 0xf1, id, 0, 0, 0, 0]);
        self.sent.push(id);
        match fault {
            "unsupported" => return vec![hex("037f2231")],
            "mixed parts" if matches!(id, 0x91 | 0x12 | 0x24) => return vec![hex("037f2231")],
            "unsupported then silence" if id == 0x11 => return vec![hex("037f2231")],
            "unsupported then silence" | "silent part" => return vec![],
            "negative plus extra" => return vec![hex("037f2231"), hex("0462f11141")],
            "negative other service" => return vec![hex("037f1931")],
            "pending only" => return vec![hex("037f2278")],
            "conditions" => return vec![hex("037f2222")],
            "denied" if id == 0x91 => return vec![hex("037f2233")],
            "empty" => return vec![hex("0362f111")],
            "wrong did" => return vec![hex("0462f19141")],
            "wrong group" => return vec![hex("0462f21141")],
            "wrong multi" => return vec![hex("100E62F191544553")],
            "oversize" => return vec![hex("104462F111544553")],
            "boundaries" if id == 0x11 => return vec![hex("0462f11141")],
            _ => {}
        }

        let mut reply = vec![0x62, 0xf1, id];
        if fault == "boundaries" && id == 0x91 {
            reply.extend([b'X'; 64]);
        } else {
            reply.extend(format!("TEST-1{id:02X}-AA").bytes());
        }
        let mut frames = vec![];
        if fault == "pending" {
            frames.push(hex("037f2278"));
        }
        let mut first = vec![0x10, reply.len() as u8];
        first.extend(&reply[..6]);
        frames.push(first);
        for (i, chunk) in reply[6..].chunks(7).enumerate() {
            let mut frame = vec![0x21 + i as u8];
            frame.extend(chunk);
            self.pending.push(frame);
        }
        frames
    }
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let Route(node, tx, rx, _) = self.route;
        let fault = self.fake.fault;
        if word(b, 8) != 8 {
            if word(b, 8) == 12 && !self.sent.is_empty() && fault == "stop at power" {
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
            match self.fake.stage {
                0 => {
                    assert!(self.fake.reads.is_empty());
                    assert_eq!(b[32..], hex("0322f19000000000"));
                }
                _ => assert_eq!(b[32..], hex("3000000000000000")),
            }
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
        if fault != "missing confirmation" {
            ack.extend(done);
        }
        let id = if fault == "wrong source" { rx + 1 } else { rx };
        for (i, frame) in self.frames(&b[32..]).iter().enumerate() {
            let mut msg = Fake::incoming(node, id, frame);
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

fn run(route: Route, fault: &'static str) -> (String, crate::Analysis, Peer) {
    let source = route.3;
    let vin = if route.1 > 0x7ff {
        "4C4D414D373338"
    } else {
        "4D463145343041"
    };
    let reference = format!(
        "(0.0) {source}#101462F19053414C\n(0.1) {source}#21{vin}\n(0.2) {source}#2241313233343536\n"
    );
    let request = parts::plan_read(&reference, source).unwrap();
    let control = Arc::new(SurveyControl::default());
    let mut peer = Peer {
        route,
        fake: Fake {
            fault,
            fail_at: if fault == "filter removal" { 14 } else { 0 },
            stop_after_vin: (fault == "stop after vin").then(|| control.clone()),
            ..Default::default()
        },
        control: control.clone(),
        pending: vec![],
        sent: vec![],
    };
    let (note, log) = exchange(&mut peer, Mode::Parts(request, control));
    assert_eq!(peer.fake.ops.iter().filter(|n| **n == 13).count(), 1);
    assert_eq!(peer.fake.ops.iter().filter(|n| **n == 14).count(), 1);
    assert!(peer.fake.ops.ends_with(&[7, 5]), "{fault} {note}");
    let annotated = crate::annotate_scan(log.clone(), note.clone(), "parts".into(), 2008);
    let valid = crate::capture::module_read::checked("parts", annotated).is_some();
    assert_eq!(
        valid,
        !note.contains("Incomplete") && !note.contains("Cleanup"),
        "{fault} {note}"
    );
    (note, crate::analyze(log), peer)
}

#[test]
fn identify_on_both_buses_and_widths_after_pending() {
    for route in ROUTES {
        let (note, a, peer) = run(route, "pending");
        assert!(!note.contains("Incomplete"), "{note}");
        assert_eq!(peer.sent, IDS);
        assert!(peer.pending.is_empty());
        assert_eq!((a.damaged, a.skipped, a.vins.len()), (0, 0, 1));
        assert!(a.samples.is_empty() && a.faults.is_empty());
        assert_eq!(a.module_parts.len(), IDS.len());
        for (part, id) in a.module_parts.iter().zip(IDS) {
            assert_eq!(part.source, route.3);
            assert_eq!(part.identifier, format!("F1{id:02X}"));
            assert!(!part.role.is_empty() && !part.conflict);
            let text = format!("TEST-1{id:02X}-AA");
            assert_eq!(part.value.as_ref(), Some(&text));
            assert_eq!(hex(&part.hex), text.as_bytes());
        }
    }
}

#[test]
fn filter_failure_never_erases_read_parts_or_implies_clean_shutdown() {
    let (note, a, peer) = run(PCM, "filter removal");
    assert_eq!(peer.sent, IDS);
    assert_eq!(a.module_parts.len(), IDS.len());
    assert!(note.contains("Incomplete session") && note.contains("Cleanup uncertain"));
    assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
}

#[test]
fn accepted_length_boundaries_keep_all_bytes() {
    let (note, a, peer) = run(PCM, "boundaries");
    assert!(!note.contains("Incomplete"), "{note}");
    assert_eq!(peer.sent, IDS);
    assert_eq!(a.module_parts.len(), IDS.len());
    assert_eq!(a.module_parts[0].hex, "41");
    assert_eq!(a.module_parts[1].hex, "58".repeat(64));
}

#[test]
fn out_of_range_is_specific_to_one_read() {
    let (note, a, peer) = run(PCM, "mixed parts");
    assert!(!note.contains("Incomplete"), "{note}");
    assert_eq!(peer.sent, IDS);
    let received: Vec<_> = a
        .module_parts
        .iter()
        .map(|p| p.identifier.as_str())
        .collect();
    assert_eq!(received, ["F111", "F113", "F188"]);
    let (_, a, peer) = run(PCM, "unsupported");
    assert_eq!(peer.sent, IDS);
    assert!(a.module_parts.is_empty());
    let (note, a, peer) = run(PCM, "unsupported then silence");
    assert!(note.contains("Incomplete"), "{note}");
    assert_eq!(peer.sent, [0x11, 0x91]);
    assert!(a.module_parts.is_empty());
}

#[test]
fn vin_gate_must_pass_before_any_part_read() {
    for fault in [
        "negative",
        "silent",
        "sequence",
        "wrong service",
        "different vehicle",
        "stop after vin",
        "power loss",
    ] {
        let (note, _, peer) = run(PCM, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert!(peer.sent.is_empty(), "{fault} {note}");
    }
}

#[test]
fn malformed_header_withholds_flow_control() {
    for fault in [
        "wrong multi",
        "oversize",
        "wrong did",
        "wrong group",
        "empty",
        "wrong source",
    ] {
        let (note, _, peer) = run(PCM, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.sent, [0x11]);
        assert_eq!(peer.fake.reads.len(), 3, "{fault} {note}");
    }
}

#[test]
fn stop_on_error_or_cancellation_without_retry() {
    for fault in [
        "negative other service",
        "negative plus extra",
        "conditions",
        "silent part",
        "pending only",
        "missing confirmation",
        "truncated",
        "broken sequence",
        "extra",
        "stop after first",
        "stop at power",
        "power after first",
    ] {
        let (note, _, peer) = run(PCM, fault);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.sent, [0x11], "{fault} {note}");
    }
    let (note, a, peer) = run(PCM, "denied");
    assert!(note.contains("Incomplete"), "{note}");
    assert_eq!(peer.sent, [0x11, 0x91]);
    assert_eq!(a.module_parts.len(), 1);
    assert_eq!(a.module_parts[0].identifier, "F111");
}
