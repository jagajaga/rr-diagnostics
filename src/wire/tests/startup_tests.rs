//! Synthetic cold starts. These test host behavior, never device compatibility.
use super::*;

#[derive(Default)]
struct Cold {
    fake: Fake,
    fault: &'static str,
    polls: usize,
}

impl Pipe for Cold {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        assert!(self.fake.queue.is_empty());
        self.fake.send(data)?;
        let op = word(data, 8);
        if op == 13 {
            self.fake.queue[1][11] = word(data, 10) as u8;
            // The common peer appends traffic behind every pass filter. A detached
            // adapter has only the 28-byte reply, split into 13-byte transfers.
            self.fake.queue.truncate(3);
            self.fake.queue[2].truncate(2);
            if self.fault == "traffic" {
                // Unsolicited frame in place of the expected filter response.
                self.fake.queue.clear();
                self.fake
                    .queue
                    .push_front(Fake::incoming(CAN, 0x720, &[0xab; 8]));
            }
        }
        if !matches!(op, 0x103 | 0x109) {
            return Ok(());
        }
        let mut r: Vec<_> = self.fake.queue.drain(..).flatten().collect();
        if op == 0x103 {
            match self.fault {
                "lost jump" => return Ok(()),
                "bad ack" => r[24] = 1,
                "running" | "bad status" => {
                    r[16] = 7;
                    r.truncate(24);
                    r.extend(b"Board already in firmware\0");
                    if self.fault == "bad status" {
                        r.push(0);
                    }
                }
                _ => {}
            }
        } else if !self.fake.ops.contains(&0x103) {
            set_board_state(&mut r, 2);
            if self.fault == "conflict" {
                r[20] = 1;
            }
        } else if self.fake.ops.contains(&3) {
            // Device open resets the tick.
            r[20..24].fill(0);
        } else {
            self.polls += 1;
            match self.fault {
                "lost poll" => return Ok(()),
                "wrong version" => r[40] ^= 1,
                "wrong boot" => r[36] ^= 1,
                "wrong type" => r[24] = 6,
                "unknown state" => r[25] = 3,
                "short poll" => r.truncate(44),
                "stale" => r[10] -= 1,
                "conflicting poll" => r[25] = 2,
                "never ready" => set_board_state(&mut r, 2),
                "delay" if self.polls == 1 => set_board_state(&mut r, 2),
                "delay" if self.polls == 2 => r[20..24].fill(0),
                _ => {}
            }
        }
        let n = (r.len() - 4) as u16;
        r[..2].copy_from_slice(&n.to_le_bytes());
        r[2..4].copy_from_slice(&(n ^ 0x51e6).to_le_bytes());
        self.fake.queue.extend(r.chunks(13).map(<[u8]>::to_vec));
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

#[test]
fn cold_usb_waits_for_matching_running_tick_before_obd() {
    for fault in ["delay", "running"] {
        let mut peer = Cold {
            fault,
            ..Default::default()
        };
        let (note, _) = exchange(&mut peer, Mode::Obd);
        assert!(note.contains("4 received"), "{note}");
        let mut expected = vec![0x100, 0x109, 0x103];
        expected.extend(vec![0x109; if fault == "delay" { 3 } else { 1 }]);
        expected.extend([3, 0x109, 12, 6, 18, 13, 8, 12, 8, 12, 12, 14, 7, 5]);
        assert_eq!(peer.fake.ops, expected);
        assert_eq!(
            peer.fake.requests[2],
            hex("0c00ea51010000000301030000000000")
        );
    }
}

#[test]
fn invalid_or_lost_boot_replies_never_open_or_retry() {
    for fault in [
        "conflict",
        "lost jump",
        "bad ack",
        "bad status",
        "lost poll",
        "wrong version",
        "wrong boot",
        "wrong type",
        "unknown state",
        "short poll",
        "stale",
        "conflicting poll",
    ] {
        let mut peer = Cold {
            fault,
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Obd);
        let mut expected = vec![0x100, 0x109];
        if fault != "conflict" {
            expected.push(0x103);
            if !matches!(fault, "lost jump" | "bad ack" | "bad status") {
                expected.push(0x109);
            }
        }
        assert_eq!(peer.fake.ops, expected, "{fault} {note}");
        assert!(
            note.contains("Incomplete") && log.is_empty(),
            "{fault} {note}"
        );
    }
}

#[test]
fn bootloader_cannot_extend_the_startup_deadline() {
    let mut peer = Cold {
        fault: "never ready",
        ..Default::default()
    };
    let (note, log) = exchange(&mut peer, Mode::Obd);
    assert!(
        note.contains("Firmware startup timed out") && log.is_empty(),
        "{note}"
    );
    assert_eq!(&peer.fake.ops[..3], &[0x100, 0x109, 0x103]);
    assert!((1..=50).contains(&peer.polls));
    assert!(peer.fake.ops[3..].iter().all(|op| *op == 0x109));
}

#[test]
fn serial_cold_start_uses_board_queries_only_until_ready() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut peer, host) = TTYPort::pair().unwrap();
    peer.set_timeout(Duration::from_secs(3)).unwrap();
    let other = std::thread::spawn(move || {
        let mut cold = Cold {
            fault: "delay",
            ..Default::default()
        };
        cold.fake.power_lost = true;
        for (i, op) in [0x109, 0x103, 0x109, 0x109, 0x109, 3, 0x109, 12, 5]
            .into_iter()
            .enumerate()
        {
            let payload: &[u8] = if op == 12 { &[3, 0, 0, 0] } else { &[] };
            let mut data = vec![0; 16 + payload.len()];
            peer.read_exact(&mut data).unwrap();
            assert_eq!(data, request(DEVICE, op, i as u16 + 1, payload));
            cold.send(&data).unwrap();
            for chunk in cold.fake.queue.drain(..) {
                peer.write_all(&chunk).unwrap();
            }
        }
        peer
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, Mode::Obd);
    drop(other.join().unwrap());
    assert!(
        log.is_empty() && note.contains("Missing vehicle power"),
        "{note}"
    );
}

#[test]
fn disconnected_startup_never_opens_device_or_channel() {
    for fault in [
        "delay",
        "conflict",
        "lost jump",
        "bad ack",
        "wrong version",
        "wrong boot",
        "wrong type",
        "lost poll",
        "stale",
    ] {
        let mut peer = Cold {
            fault,
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::StartupOnly);
        assert!(
            log.is_empty() && !note.contains("received frames"),
            "{note}"
        );
        assert_eq!(
            note.starts_with("Started · Board 5 · status 1"),
            fault == "delay",
            "{note}"
        );
        assert_eq!(
            note.contains("Incomplete session"),
            fault != "delay",
            "{note}"
        );
        let mut expected = vec![0x100, 0x109];
        if fault != "conflict" {
            expected.push(0x103);
            if !matches!(fault, "lost jump" | "bad ack") {
                expected.extend(vec![0x109; if fault == "delay" { 3 } else { 1 }]);
            }
        }
        assert_eq!(peer.fake.ops, expected, "{fault}");
    }
    for fw_bad in [false, true] {
        let mut peer = Fake {
            fw_bad,
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::StartupOnly);
        assert_eq!(note.starts_with("Already running"), !fw_bad, "{note}");
        assert!(log.is_empty());
        assert_eq!(peer.ops, [0x100, 0x109]);
    }
    for name in ["startup", "cdc-startup"] {
        let reply = crate::mongoose::jlr_capture(name.into(), false);
        assert!(reply.note.contains("confirmation required") && reply.log.is_empty());
    }
}

#[test]
fn disconnected_serial_startup_stops_after_the_ready_reply() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut peer, host) = TTYPort::pair().unwrap();
    peer.set_timeout(Duration::from_secs(3)).unwrap();
    let other = std::thread::spawn(move || {
        let mut cold = Cold::default();
        for (i, op) in [0x109, 0x103, 0x109].into_iter().enumerate() {
            let mut data = [0; 16];
            peer.read_exact(&mut data).unwrap();
            assert_eq!(data.as_slice(), request(DEVICE, op, i as u16 + 1, &[]));
            cold.send(&data).unwrap();
            for chunk in cold.fake.queue.drain(..) {
                peer.write_all(&chunk).unwrap();
            }
        }
        peer
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, Mode::StartupOnly);
    let mut peer = other.join().unwrap();
    assert!(
        note.starts_with("Started") && note.contains("nonzero tick") && log.is_empty(),
        "{note}"
    );
    assert!(!matches!(peer.read(&mut [0; 16]), Ok(1..)));
}

#[test]
fn guided_adapter_does_not_send_diagnostic_payloads() {
    let mut peer = Cold::default();
    let board = adapter_check(&mut peer, || true).unwrap();
    assert!(board.reference_match() && board.state == 1);
    assert_eq!(
        peer.fake.ops,
        [
            0x100, 0x109, 0x103, 0x109, 6, 0x12, 0x10, 7, 6, 0x12, 13, 13, 14, 14, 7, 6, 0x12, 13,
            13, 14, 14, 7
        ]
    );
    for frame in &peer.fake.requests[4..8] {
        assert_eq!(word(frame, 4), pin8::LINE);
    }
    for (failure, fault) in [
        (6, AdapterFailure::Pin8),
        (0x12, AdapterFailure::Pin8),
        (0x10, AdapterFailure::Pin8),
        (7, AdapterFailure::Cleanup),
    ] {
        let mut warm = Fake {
            fail_at: failure,
            ..Default::default()
        };
        assert_eq!(adapter_check(&mut warm, || true).unwrap_err(), fault);
        assert_eq!(warm.ops.last(), Some(&7));
        assert!(!warm.ops.iter().any(|op| matches!(op, 0x103 | 3 | 8 | 12)));
    }
    let mut changed = Fake::default();
    assert_eq!(
        adapter_check(&mut changed, || false).unwrap_err(),
        AdapterFailure::Changed
    );
    assert_eq!(changed.ops, [0x100, 0x109]);
    let mut mismatch = Fake {
        fw_bad: true,
        ..Default::default()
    };
    assert_eq!(
        adapter_check(&mut mismatch, || true).unwrap_err(),
        AdapterFailure::Startup
    );
    assert_eq!(mismatch.ops, [0x100, 0x109]);
}

#[test]
fn guided_adapter_blocks_active_frames_and_wrong_pin_pairs() {
    let mut fake = Fake::default();
    let mut gate = Detached(&mut fake);
    for cmd in [
        request(CAN, 8, 1, &[0; 16]),
        request(MS, 8, 1, &[]),
        request(pin8::LINE, 8, 1, &[]),
        request(DEVICE, 3, 1, &[]),
        request(CAN, 6, 1, &[0, 0, 0, 0, 0x20, 0xa1, 7, 0]),
        request(MS, 0x12, 1, &[1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0]),
    ] {
        assert!(gate.send(&cmd).is_err());
    }
    assert!(fake.ops.is_empty());
    let mut traffic = Cold {
        fault: "traffic",
        ..Default::default()
    };
    assert_eq!(
        adapter_check(&mut traffic, || true).unwrap_err(),
        AdapterFailure::Hs
    );
    assert_eq!(traffic.fake.ops.last(), Some(&7));
    assert!(!traffic.fake.requests.iter().any(|b| word(b, 4) == MS));
    let mut failed = Cold::default();
    failed.fake.fail_at = 13;
    assert_eq!(
        adapter_check(&mut failed, || true).unwrap_err(),
        AdapterFailure::Hs
    );
    assert_eq!(failed.fake.ops.last(), Some(&7));
    assert!(!failed.fake.requests.iter().any(|b| word(b, 4) == MS));
}
