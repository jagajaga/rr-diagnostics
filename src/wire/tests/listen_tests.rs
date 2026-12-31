//! Synthetic serial responses, including split reads and merged CAN traffic.
use super::*;

#[derive(Default)]
struct Peer {
    fake: Fake,
    fault: &'static str,
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        self.fake.send(b)?;
        let route = word(b, 4);
        match word(b, 8) {
            0x109 if self.fault == "cold" && !self.fake.ops.contains(&0x103) => {
                let mut r: Vec<_> = self.fake.queue.drain(..).flatten().collect();
                set_board_state(&mut r, 2);
                self.fake.queue.push_back(r);
            }
            12 if self.fault == "power loss" && self.fake.ops.contains(&7) => {
                let mut r: Vec<_> = self.fake.queue.drain(..).flatten().collect();
                r[28..32].fill(0);
                self.fake.queue.push_back(r);
            }
            6 | 14 => {
                self.fake
                    .queue
                    .push_front(Fake::incoming(route, 0x112233, &[9; 8]));
            }
            13 => {
                let mut r: Vec<_> = self.fake.queue.drain(..).flatten().collect();
                match self.fault {
                    "silent" => r.truncate(28),
                    "wrong bus" => r[35] ^= 0x10,
                    "malformed" => r[54] ^= 1,
                    _ => {
                        r.extend(Fake::incoming(route, 0x18daf110, &[1; 8]));
                        r.extend(Fake::incoming(route, 0x720, &[2; 8]));
                        let mut echo = Fake::incoming(route, 0x18daf114, &[3; 8]);
                        echo[16] = 1;
                        r.extend(echo);
                        if route == MS {
                            r.extend(Fake::incoming(route, 0x1234, &[4; 8]));
                        }
                    }
                }
                self.fake.queue.push_back(r);
            }
            _ => {}
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

#[test]
fn listen_29_two_channels_receive_only() {
    for fault in ["", "cold", "silent"] {
        let mut peer = Peer {
            fault,
            ..Default::default()
        };
        let (log, totals) = listen_29(&mut peer, || true).unwrap();
        if fault == "silent" {
            assert!(log.is_empty());
            assert_eq!(totals, [0; 4]);
        } else {
            assert_eq!(totals, [2, 1, 3, 2]);
            assert_eq!(log.lines().count(), 5);
            assert!(log.contains(" hs0 18DAF110#ABABABABABABABAB\n"));
            assert!(log.contains(" ms0 00001234#0404040404040404\n"));
            assert!(!log.contains("#0202") && !log.contains("#0303"));
        }
        let mut ops = vec![0x109];
        if fault == "cold" {
            ops.extend([0x103, 0x109]);
        }
        for (node, rate) in [(CAN, 500000), (MS, 125000)] {
            let at = ops.len();
            ops.extend([12, 6, 18, 13, 14, 7]);
            let sent = &peer.fake.requests[at..at + 6];
            assert_eq!(word(&sent[0], 4), DEVICE);
            assert!(sent[1..].iter().all(|p| word(p, 4) == node));
            assert_eq!(long(&sent[1], 16), 0x10000100);
            assert_eq!(long(&sent[1], 20), rate);
            assert_eq!(sent[3][16..], hex("00000000000101040000000000000000"));
            assert_eq!(sent[4][16..], hex("000000000c492000"));
        }
        assert_eq!(peer.fake.ops, ops);
    }
}

#[test]
fn listen_29_stops_before_second_bus_on_error() {
    for fault in ["power loss", "malformed", "wrong bus", "hs close"] {
        let mut peer = Peer {
            fault,
            fake: Fake {
                fault,
                ..Default::default()
            },
        };
        assert!(listen_29(&mut peer, || true).is_err(), "{fault}");
        assert!(peer.fake.ops.windows(2).any(|ops| ops == [14, 7]));
        assert!(peer.fake.requests.iter().all(|p| word(p, 4) != MS));
    }
    for op in [0x109, 12, 6, 18, 13, 14, 7] {
        let mut peer = Fake {
            fail_at: op,
            ..Default::default()
        };
        assert!(listen_29(&mut peer, || true).is_err());
        assert_eq!(peer.ops.iter().filter(|o| **o == op).count(), 1);
        assert_eq!(peer.ops.contains(&6), peer.ops.contains(&7));
        assert!(peer.requests.iter().all(|p| word(p, 4) != MS));
    }
}

#[test]
fn listen_29_checks_firmware_power_and_approval() {
    for mut peer in [
        Fake {
            fw_bad: true,
            ..Default::default()
        },
        Fake {
            fault: "boot mismatch",
            ..Default::default()
        },
        Fake {
            power_lost: true,
            ..Default::default()
        },
    ] {
        assert!(listen_29(&mut peer, || true).is_err());
        assert!(!peer.ops.contains(&6));
    }
    let mut peer = Fake::default();
    assert!(listen_29(&mut peer, || false).is_err());
    assert!(peer.ops.is_empty());
    for (until, expected) in [
        (3, &[0x109, 12][..]),
        (4, &[0x109, 12, 6, 7]),
        (5, &[0x109, 12, 6, 18, 7]),
        (6, &[0x109, 12, 6, 18, 13, 14, 7]),
    ] {
        let checks = std::cell::Cell::new(0);
        let mut peer = Fake::default();
        assert!(
            listen_29(&mut peer, || {
                checks.set(checks.get() + 1);
                checks.get() < until
            })
            .is_err()
        );
        assert_eq!(peer.ops, expected);
    }
}

#[test]
fn listen_29_uses_serial_without_echo_and_waits_for_each_bus() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};

    let (mut port, host) = TTYPort::pair().unwrap();
    port.set_timeout(Duration::from_secs(5)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer::default();
        let mut started = Instant::now();
        for op in [0x109, 12, 6, 18, 13, 14, 7, 12, 6, 18, 13, 14, 7] {
            let mut packet = vec![0; 16];
            port.read_exact(&mut packet).unwrap();
            assert_eq!(word(&packet, 8), op);
            packet.resize(usize::from(word(&packet, 0)) + 4, 0);
            port.read_exact(&mut packet[16..]).unwrap();
            peer.send(&packet).unwrap();
            if op == 13 {
                started = Instant::now();
            }
            if op == 14 {
                assert!(started.elapsed() >= Duration::from_millis(1950));
            }
            for chunk in peer.fake.queue.drain(..) {
                port.write_all(&chunk).unwrap();
            }
        }
        port
    });
    let mut pipe = crate::mongoose::serial_test_pipe(host);
    let result = listen_29(&mut pipe, || true);
    let mut port = other.join().unwrap();
    assert_eq!(result.unwrap().1, [2, 1, 3, 2]);
    port.set_timeout(Duration::from_millis(50)).unwrap();
    assert_eq!(
        port.read(&mut [0]).unwrap_err().kind(),
        std::io::ErrorKind::TimedOut
    );
}

#[test]
fn activity_watch_cancel_and_strict_approval() {
    assert!(
        crate::activity_capture(false, Default::default())
            .log
            .is_empty()
    );
    let control = SurveyControl::default();
    let mut fake = Fake::default();
    let r = listen::activity(&mut fake, &control, || {
        if control.progress() > 0 {
            control.stop();
        }
        true
    });
    assert!(r.note.contains("Incomplete session"), "{}", r.note);
    assert!(!fake.ops.contains(&8) && fake.ops.ends_with(&[14, 7]));
    assert!(crate::inspect_log(r.log.clone(), true).truncated);
    assert!(crate::inspect_log(r.log, false).packets.is_empty());
}

#[test]
fn invalid_expected_reply_is_never_silent() {
    let mut fake = Fake::default();
    let mut reader = link(&mut fake);
    reader.channel = Some(CAN);
    reader.extended = true;
    reader.discovering = true;
    reader.inbox.rx = Some(0x18daf110);
    let mut data = Fake::incoming(CAN, 0x18daf110, &[7; 8]);
    data[17] = 0;
    assert!(reader.ingest(&data[4..]).unwrap_err().contains("18DAF110"));
    reader.discovering = false;
    reader.listen_ids = Some(Default::default());
    reader.filters.push(1);
    reader.ingest(&data[4..]).unwrap();
    assert_eq!(reader.rejected_can, 1);
    assert_eq!(reader.count, 0);
}

#[test]
fn activity_watch_serial_windows() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut port, host) = TTYPort::pair().unwrap();
    port.set_timeout(Duration::from_secs(25)).unwrap();
    let handle = std::thread::spawn(move || {
        let mut fake = Fake::default();
        for (i, bits) in [11, 29, 11].into_iter().enumerate() {
            let mut start = Instant::now();
            let ops = if i == 0 {
                vec![0x109, 12, 6, 18, 13, 14, 7]
            } else {
                vec![12, 6, 18, 13, 14, 7]
            };
            for op in ops {
                let mut packet = vec![0; 16];
                port.read_exact(&mut packet).unwrap();
                packet.resize(usize::from(word(&packet, 0)) + 4, 0);
                port.read_exact(&mut packet[16..]).unwrap();
                assert_eq!(word(&packet, 8), op);
                if op == 6 {
                    assert_eq!(word(&packet, 4), CAN);
                    assert_eq!(
                        long(&packet, 16),
                        if bits == 29 { 0x10000100 } else { 0x10000000 }
                    );
                }
                if op == 13 {
                    start = Instant::now();
                }
                if op == 14 {
                    assert!(
                        start.elapsed()
                            >= Duration::from_millis(if bits == 29 { 19900 } else { 1950 })
                    );
                }
                fake.send(&packet).unwrap();
                for chunk in fake.queue.drain(..) {
                    port.write_all(&chunk).unwrap();
                }
                if op == 13 && bits == 29 {
                    std::thread::sleep(Duration::from_millis(2200));
                    port.write_all(&Fake::incoming(CAN, 0x17b452b0, &[2; 8]))
                        .unwrap();
                }
            }
        }
        port
    });
    let mut pipe = crate::mongoose::serial_test_pipe(host);
    let c = SurveyControl::default();
    let result = listen::activity(&mut pipe, &c, || true);
    let _port = handle.join().unwrap();
    assert_eq!(c.progress(), 12);
    assert!(
        result
            .note
            .contains("added 1 [17B452B0] · absent 1 [18DAF110]"),
        "{}",
        result.note
    );
    let a = crate::inspect_log(result.log, true);
    assert_eq!(a.packets.len(), 4);
    assert!(!a.truncated && a.faults.is_empty() && a.vins.is_empty());
    assert_eq!(c.recent_routes().len(), 3);
}

#[test]
fn dashboard_receive_only_with_markers() {
    // Shorten the interval only. Exercise all 90 windows and the same adapter
    // packets, frame limits, marker lifecycle and cleanup as a parked capture.
    let mut fake = Fake::default();
    let control = SurveyControl::default();
    assert_eq!(control.mark_display(), 0);
    let at = std::cell::Cell::new(false);
    let result = listen::watch_windows(
        &mut fake,
        &control,
        || {
            // The marker gate opens only once the filter has been acknowledged.
            if !at.get() && control.mark_display() == 1 {
                at.set(true);
                for i in 2..=32 {
                    assert_eq!(control.mark_display(), i);
                }
                assert_eq!(control.mark_display(), 0);
            }
            true
        },
        true,
        Duration::from_millis(40),
    );
    assert!(at.get());
    assert_eq!(control.mark_display(), 0);
    assert_eq!(control.progress(), 90);
    assert_eq!(fake.ops, [0x109, 12, 6, 18, 13, 14, 7]);
    let sent = &fake.requests[2..];
    assert!(sent.iter().all(|p| word(p, 4) == MS));
    assert_eq!(long(&sent[0], 16), 0x10000100);
    assert_eq!(long(&sent[0], 20), 125000);
    assert_eq!(&sent[1][16..], &[1, 0, 0, 0, 3, 0, 0, 0, 11, 0, 0, 0]);
    assert_eq!(&sent[2][16..], hex("00000000000101040000000000000000"));
    assert!(
        result
            .note
            .starts_with("Dashboard recording complete · 90 windows · MS-CAN\n"),
        "{}",
        result.note
    );
    let log = &result.log;
    assert!(log.starts_with("# rr-dashboard-v1\n# window 1/90 · 29-bit\n"));
    let marks: String = (1..=32).map(|i| format!("# display-mark {i}\n")).collect();
    assert!(log.contains(&format!("{marks}(")));
    assert_eq!(log.matches("# display-mark ").count(), 32);
    assert_eq!(log.matches("# observed ").count(), 90);
    assert!(log.contains("# result Dashboard recording complete · 90 windows · MS-CAN\n"));
    assert!(control.recent_routes()[0].starts_with("90/90"));
}

#[test]
fn dashboard_stop_retains_frames_and_closes_marker_gate() {
    let control = SurveyControl::default();
    let mut fake = Fake::default();
    let result = listen::watch_windows(
        &mut fake,
        &control,
        || {
            if control.progress() == 1 {
                assert_eq!(control.mark_display(), 1);
                control.stop();
                assert_eq!(control.mark_display(), 0);
            }
            true
        },
        true,
        Duration::from_millis(40),
    );
    assert!(result.note.starts_with("Incomplete session"));
    assert!(result.log.contains(" ms0 18DAF110#ABABABABABABABAB\n"));
    assert!(result.log.contains("# display-mark 1\n# result Incomplete"));
    assert!(fake.ops.ends_with(&[14, 7]));
    assert!(!fake.ops.contains(&8));
    assert_eq!(control.mark_display(), 0);
}

#[test]
fn dashboard_requires_approval_and_rejects_bad_data() {
    let unconfirmed = crate::mongoose::dashboard_capture(false, Default::default());
    assert!(unconfirmed.log.is_empty() && unconfirmed.note.contains("confirmation"));
    for fault in ["malformed", "wrong bus", "disconnect"] {
        let control = SurveyControl::default();
        let mut peer = Peer {
            fault,
            ..Default::default()
        };
        let result = listen::dashboard(&mut peer, &control, || {
            fault != "disconnect" || control.progress() == 0 && control.mark_display() == 0
        });
        assert!(
            result.note.starts_with("Incomplete session"),
            "{}",
            result.note
        );
        assert!(result.log.contains("# result Incomplete session"));
        assert!(!peer.fake.ops.contains(&8) && peer.fake.ops.ends_with(&[14, 7]));
        assert_eq!(control.mark_display(), 0);
    }
}
