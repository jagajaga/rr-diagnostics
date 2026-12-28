//! Inject transport faults between otherwise successful adapter commands.
use super::*;

struct Peer {
    fake: Fake,
    fault: &'static str,
}

impl Pipe for Peer {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.fake.send(data)?;
        let node = word(data, 4);
        let op = word(data, 8);
        let prior = self.fake.reads.len();
        if op == 8 && prior == 1 {
            let mut messages: Vec<u8> = self.fake.queue.drain(..).flatten().collect();
            // The scripted peer returns a 28-byte queue ack, 24-byte
            // completion and one 40-byte CAN data envelope.
            assert_eq!(messages.len(), 92);
            match self.fault {
                "early" => messages[28..].rotate_left(24),
                "duplicate confirmation" => {
                    messages.splice(52..52, messages[28..52].to_vec());
                }
                "high byte" => messages[39] = 1,
                "partial OBD" => messages.push(0x24),
                _ => {}
            }
            self.fake.queue.push_back(messages);
        }
        let extra = || Fake::incoming(CAN, self.fake.id, &[3, 0x7f, 0x22, 0x31]);
        if op == 8 && prior == 2 {
            match self.fault {
                "extra" => self.fake.queue.push_back(extra()),
                "partial" => self.fake.queue.push_back(vec![0x24]),
                _ => {}
            }
        }
        if node == DEVICE && op == 12 && prior == 2 && self.fault == "late" {
            // The quiet window has ended. The extra response arrives while
            // the host waits for power, before sending a fault request.
            self.fake.queue.push_front(extra());
        }
        if op == 5 && self.fault == "trailing" {
            self.fake.queue.back_mut().unwrap().push(0x24);
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

fn peer(fault: &'static str) -> Peer {
    Peer {
        fake: Fake::default(),
        fault,
    }
}

#[test]
fn discovery_and_quick_survey_stop_on_ambiguous_vin_windows() {
    for fault in [
        "extra",
        "partial",
        "late",
        "early",
        "duplicate confirmation",
        "high byte",
    ] {
        for mode in [
            Mode::Discover(Bus::Hs29),
            Mode::Survey(2008, "3.6 TDV8".into(), Default::default()),
        ] {
            let mut p = peer(fault);
            let (note, _) = exchange(&mut p, mode);
            assert!(note.contains("Incomplete session"), "{fault} {note}");
            assert!(p.fake.ops.ends_with(&[14, 7, 5]), "{fault} {note}");
            let expected = if matches!(fault, "extra" | "partial" | "late") {
                2
            } else {
                1
            };
            assert_eq!(p.fake.reads.len(), expected, "{fault} {note}");
            assert!(!p.fake.reads.iter().any(|r| r[1] == 0x19));
        }
    }
}

#[test]
fn obd_rejects_bad_windows_before_a_second_request() {
    for fault in [
        "early",
        "partial OBD",
        "duplicate confirmation",
        "high byte",
    ] {
        let mut p = peer(fault);
        let (note, _) = exchange(&mut p, Mode::Obd);
        assert!(note.contains("Incomplete session"), "{fault} {note}");
        assert_eq!(p.fake.reads.len(), 1, "{fault} {note}");
        assert!(p.fake.ops.ends_with(&[14, 7, 5]));
    }
}

#[test]
fn power_cannot_accept_a_buffered_or_unmatched_command_reply() {
    let valid = hex("1c00fa51000001000c800100000000000000000034991e0003000000f9360000");
    // Sequence 1 after rollover. Even one byte already in the decoder
    // disqualifies a matching response. A split read after send is valid.
    for prefix in [1, 3, 4, 12, valid.len()] {
        let mut fake = Fake::default();
        fake.queue.push_back(valid[prefix..].to_vec());
        let mut io = link(&mut fake);
        io.seq = 255;
        io.rx.extend(&valid[..prefix]);
        assert!(io.power().unwrap_err().contains("began before"));
    }
    for i in [4, 6, 8, 10, 11] {
        let mut stale = valid.clone();
        stale[i] ^= 1;
        let mut fake = Fake::default();
        fake.queue.push_back(stale);
        let mut io = link(&mut fake);
        io.opened = true;
        io.seq = 255;
        assert!(io.power().unwrap_err().contains("Unexpected adapter reply"));
    }
}

#[test]
fn filter_failure_and_trailing_close_data_reach_saved_evidence() {
    for fault in ["filter", "trailing"] {
        let mut p = peer(fault);
        if fault == "filter" {
            p.fake.fail_at = 14
        }
        let (note, log) = exchange(&mut p, Mode::Discover(Bus::Ms11));
        assert!(p.fake.ops.ends_with(&[7, 5]));
        assert_eq!(p.fake.ops.iter().filter(|&&op| op == 14).count(), 1);
        let a = crate::analyze(crate::annotate_scan(log, note.clone(), "uds".into(), 2010));
        let outcome = a.scan_outcome.unwrap();
        assert!(outcome.cleanup_uncertain, "{fault} {note}");
        assert_eq!(outcome.incomplete, fault == "filter");
        assert!(a.vins.len() == 1 && a.faults.len() == 2);
    }
}
