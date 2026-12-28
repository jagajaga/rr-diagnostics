//! Synthetic adapters only. The expected bus and ID pairs below come from the
//! ten-step car_number_addresses.json, independent of the driver's route builder.
use super::*;
use std::sync::Arc;

const ROUTES: [(u16, u32, u32); 10] = [
    (CAN, 0x7b4, 0x7bc),
    (CAN, 0x756, 0x75e),
    (CAN, 0x726, 0x72e),
    (MS, 0x726, 0x72e),
    (CAN, 0x7e0, 0x7e8),
    (CAN, 0x18da2af1, 0x18daf12a),
    (MS, 0x18da52f1, 0x18daf152),
    (CAN, 0x18da10f1, 0x18daf110),
    (MS, 0x18da80f1, 0x18daf180),
    (MS, 0x18dad8f1, 0x18daf1d8),
];
const QUERY: [u8; 8] = [3, 0x22, 0xf1, 0x90, 0, 0, 0, 0];
const CONTINUE: [u8; 8] = [0x30, 0, 0, 0, 0, 0, 0, 0];

struct Peer {
    fake: Fake,
    control: Arc<SurveyControl>,
    // One-based index of the first responder or failure.
    hit: usize,
    case: &'static str,
    count: usize,
    channel: Option<(u16, bool)>,
    filter: bool,
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let node = word(b, 4);
        match word(b, 8) {
            6 => {
                let (bus, id, _) = ROUTES[self.count];
                assert_eq!(node, bus);
                assert!(self.channel.is_none());
                assert_eq!(long(b, 16), if id > 0x7ff { 256 } else { 0 });
                assert_eq!(long(b, 20), if node == CAN { 500_000 } else { 125_000 });
                self.channel = Some((node, id > 0x7ff));
            }
            0x12 => {
                assert_eq!(self.channel.unwrap().0, node);
                assert_eq!(
                    (long(b, 16), long(b, 20), long(b, 24)),
                    if node == CAN { (1, 6, 14) } else { (1, 3, 11) }
                );
            }
            7 => {
                assert!(!self.filter);
                assert_eq!(self.channel.take().unwrap().0, node);
                if self.case == "failed switch" {
                    self.fake.fault = "hs close";
                }
            }
            13 => {
                assert!(!self.filter);
                let (bus, tx, rx) = ROUTES[self.count];
                assert_eq!(node, bus);
                assert_eq!(self.channel, Some((bus, tx > 0x7ff)));
                let mask: u32 = if tx > 0x7ff { 0x1fffffff } else { 0x7ff };
                assert_eq!(b[24..28], mask.to_be_bytes());
                assert_eq!(b[28..32], rx.to_be_bytes());
                self.filter = true;
            }
            14 => {
                assert!(self.filter);
                assert_eq!(self.channel.unwrap().0, node);
                self.filter = false;
            }
            8 => {
                assert!(self.filter);
                let query = b[32..] == QUERY;
                if query {
                    self.count += 1;
                    assert!(
                        self.count <= self.hit,
                        "search continued after {}",
                        self.case
                    );
                } else {
                    assert_eq!(b[32..], CONTINUE, "only VIN and flow control allowed");
                    assert_eq!(self.count, self.hit);
                }
                let (bus, tx, rx) = ROUTES[self.count - 1];
                assert_eq!(node, bus);
                assert_eq!(b[28..32], tx.to_be_bytes());
                assert_eq!(self.fake.id, rx);
                if self.count < self.hit {
                    self.fake.fault = match self.case {
                        "all quiet" => "silent",
                        "all refused" => "negative",
                        _ if self.count % 2 == 0 => "silent",
                        _ => "negative",
                    };
                    return self.fake.send(b);
                }
                self.fake.fault = match self.case {
                    "denied" | "conditions" | "pending only" | "stop after refusal" => "silent",
                    other => other,
                };
                if self.case == "disconnect" {
                    return Err("unplugged".into());
                }
                if self.case == "no confirmation" {
                    self.fake.missing_done = true;
                }
                self.fake.send(b)?;
                if query {
                    let nrc = match self.case {
                        "denied" => Some(0x33),
                        "conditions" => Some(0x22),
                        "pending only" => Some(0x78),
                        "stop after refusal" => {
                            self.control.stop();
                            Some(0x31)
                        }
                        "wrong width" | "old" | "early" | "lowercase" | "late" => {
                            // The positive first frame already contained the common SAL prefix.
                            let vin = match self.case {
                                "old" => "SALLMAMC34A123456",
                                "early" => "SALLMAMC35A123456",
                                "late" => "SALMF1E40CA123456",
                                "lowercase" => "SALmF1E40AA123456",
                                _ if tx > 0x7ff => "SALMF1E40AA123456",
                                _ => "SALLMAM738A123456",
                            };
                            self.fake.vin = vin.as_bytes().to_vec();
                            None
                        }
                        _ => None,
                    };
                    if let Some(code) = nrc {
                        self.fake
                            .queue
                            .push_back(Fake::incoming(node, rx, &[3, 0x7f, 0x22, code]));
                    }
                } else if self.case == "extra reply" {
                    self.fake
                        .queue
                        .push_back(Fake::incoming(node, rx, &[3, 0x7f, 0x22, 0x31]));
                }
                return Ok(());
            }
            _ => {}
        }
        self.fake.send(b)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

fn search(hit: usize, case: &'static str, expected: usize) -> (String, String, Peer) {
    let control = Arc::new(SurveyControl::default());
    let mut peer = Peer {
        fake: Fake {
            fw_bad: case == "unknown firmware",
            power_lost: case == "unpowered",
            stop_after_vin: (case == "stop after VIN").then(|| control.clone()),
            fail_at: if case == "device close" { 5 } else { 0 },
            ..Default::default()
        },
        control: control.clone(),
        hit,
        case,
        count: 0,
        channel: None,
        filter: false,
    };
    let (note, log) = exchange(&mut peer, Mode::VinSearch(control));
    assert_eq!(peer.count, expected, "{case} {note}");
    assert!(peer.channel.is_none() && !peer.filter, "{case} {note}");
    if case != "unknown firmware" {
        assert_eq!(peer.fake.ops.last(), Some(&5), "{case} {note}");
    }
    let saved = crate::annotate_scan(log, note.clone(), "identify".into(), 2008);
    (note, saved, peer)
}

#[test]
fn vin_only_in_documented_order_stops_on_first_positive() {
    let shown = crate::vin_search_routes();
    assert_eq!(shown.len(), ROUTES.len());
    for (i, (node, tx, rx)) in ROUTES.into_iter().enumerate() {
        let bus = if node == CAN { "hs0" } else { "ms0" };
        let source = format!("{bus} {rx:X}");
        assert_eq!(shown[i].source, source);
        assert_eq!(shown[i].request_id, format!("{tx:X}"));
        let (note, saved, peer) = search(i + 1, "valid", i + 1);
        assert_eq!(peer.control.progress() as usize, i + 1);
        assert_eq!(peer.fake.reads.len(), i + 2);
        let profile =
            crate::vehicle_match(saved.clone()).unwrap_or_else(|| panic!("{note}\n{saved}"));
        let expected = if tx > 0x7ff {
            (2008, "3.6 TDV8")
        } else {
            (2010, "5.0 V8 SC")
        };
        assert_eq!((profile.year, profile.engine.as_str()), expected);
        let a = crate::analyze(saved);
        assert_eq!(a.packets.last().unwrap().source, source);
        assert_eq!(a.vins.len(), 1);
        assert!(a.faults.is_empty());
        assert_eq!(a.scan_outcome.unwrap().unanswered_windows as usize, i / 2);
    }
}

#[test]
fn vin_boundaries_pending_and_exhaustion() {
    for (step, case, year) in [(6, "early", 2005), (1, "late", 2012), (8, "pending", 2008)] {
        let (note, saved, _) = search(step, case, step);
        assert_eq!(
            crate::vehicle_match(saved).map(|p| p.year),
            Some(year),
            "{note}"
        );
    }
    for case in ["all quiet", "all refused"] {
        let (_, saved, peer) = search(11, case, 10);
        assert_eq!(peer.fake.reads.len(), 10);
        assert!(crate::vehicle_match(saved.clone()).is_none());
        let a = crate::analyze(saved);
        assert_eq!(a.packets.len(), if case == "all quiet" { 0 } else { 10 });
        assert!(a.vins.is_empty() && a.faults.is_empty());
    }
}

#[test]
fn vin_refusals_transport_and_identity_failures() {
    for (hit, case, count) in [
        (1, "unknown firmware", 0),
        (1, "unpowered", 0),
        (9, "failed switch", 3),
        (4, "disconnect", 4),
        (2, "no confirmation", 2),
        (5, "status", 5),
        (6, "pending only", 6),
        (4, "conditions", 4),
        (8, "denied", 8),
        (3, "wrong service", 3),
        (2, "other", 2),
        (5, "wrong width", 5),
        (6, "wrong width", 6),
        (7, "old", 7),
        (5, "lowercase", 5),
        (8, "sequence", 8),
        (8, "extra reply", 8),
        (8, "device close", 8),
    ] {
        let (note, saved, _) = search(hit, case, count);
        assert!(crate::vehicle_match(saved).is_none(), "{case} {note}");
    }
}

#[test]
fn vin_requires_permission_and_honors_stop() {
    for serial in [false, true] {
        let control = Arc::new(SurveyControl::default());
        let refusal = crate::vehicle_search(serial, false, control.clone());
        assert!(refusal.log.is_empty() && refusal.note.contains("confirmation"));
        control.stop();
        let stopped = crate::vehicle_search(serial, true, control);
        assert!(stopped.log.is_empty() && stopped.note.contains("Stopped by operator"));
    }
    for case in ["stop after refusal", "stop after VIN"] {
        let (note, saved, _) = search(4, case, 4);
        assert!(note.contains("Stopped by operator"), "{case} {note}");
        if case == "stop after VIN" {
            assert_eq!(crate::analyze(saved.clone()).vins.len(), 1);
        }
        assert!(crate::vehicle_match(saved).is_none());
    }
}
