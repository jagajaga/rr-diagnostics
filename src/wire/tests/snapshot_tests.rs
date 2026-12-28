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
    collecting: bool,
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
                let recheck = self.services.contains(&2);
                self.services.push(2);
                match fault {
                    "fault changed" if recheck => hex("5902af132b2309"),
                    "status changed" if recheck => hex("5902af132b2208"),
                    "mask changed" if recheck => hex("59027f132b2209"),
                    "refused fault recheck" if recheck => hex("7f1922"),
                    "negative faults" => hex("7f1931"),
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
                let recheck = self.services.contains(&3);
                self.services.push(3);
                match fault {
                    "index changed" if recheck => hex("5903132b2203132b2302132b2204"),
                    "index reordered" if recheck => hex("5903132b2302132b2203132b2201"),
                    "refused index recheck" if recheck => hex("7f1931"),
                    "zero dtc" => hex("5903132b220300000001"),
                    "late duplicate" => hex("5903132b2203132b2302132b2203"),
                    "late wildcard" => hex("5903132b2203132b23ff"),
                    "same number" => hex("5903132b2203132b2303"),
                    "maximum" | "oversize" => {
                        let n = if fault == "maximum" { 32 } else { 33 };
                        let mut index = hex("5903");
                        for number in 1..=n {
                            index.extend([0x13, 0x2b, 0x22, number]);
                        }
                        index
                    }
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
            [6, 0x19, 6, 0x13, 0x2b, 0x22, 0xff, 0] => {
                self.services.push(6);
                match fault {
                    "wrong code" => hex("5906132b2309010c"),
                    "record status" => hex("5906132b2208010c"),
                    "short record" => hex("5906132b22"),
                    "unknown layout" => hex("5906132b22097e1234"),
                    "empty" => hex("5906132b2209"),
                    "oversize" => vec![0x59, 6, 0x13, 0x2b, 0x22, 9]
                        .into_iter()
                        .chain([0; 193])
                        .collect(),
                    "negative record" => hex("7f1931"),
                    _ => hex("5906132b2209010c020b03c804021080"),
                }
            }
            [6, 0x19, 4, 0x13, 0x2b, suffix, record, 0]
                if *suffix == 0x22 || (self.collecting && *suffix == 0x23) =>
            {
                self.services.push(4);
                self.records.push(*record);
                let mut reply = hex("5904132b2209000205040064050500c8");
                reply[4] = *suffix;
                reply[6] = *record;
                match fault {
                    "wrong code" => reply[4] ^= 1,
                    "wrong record" => reply[6] ^= 1,
                    "zero identifiers" => reply[7] = 0,
                    "short record" => reply.truncate(10),
                    "short identifier" => reply[7] = 3,
                    "stop after record" => self.control.stop(),
                    "power after record" => self.fake.power_lost = true,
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
            assert_eq!(
                b[32..],
                if self.fake.stage == 0 {
                    hex("0322f19000000000")
                } else {
                    hex("3000000000000000")
                }
            );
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
            if matches!(self.services.last(), Some(4 | 6)) {
                match fault {
                    "lost continuation" => {
                        self.pending.pop();
                    }
                    "bad sequence" => self.pending[0][0] = 0x22,
                    _ => {}
                }
            }
            frames.append(&mut self.pending);
            if self.services.last() == Some(&6) {
                match fault {
                    "stop after record" => self.control.stop(),
                    "power after record" => self.fake.power_lost = true,
                    _ => {}
                }
            }
            if self.services.last() == Some(&3) {
                match fault {
                    "stop after index" => self.control.stop(),
                    "power after index" => self.fake.power_lost = true,
                    _ => {}
                }
            }
        } else {
            assert!(
                self.services.len() < if self.collecting { 36 } else { 6 },
                "Unexpected retry"
            );
            let reply = self.response(&b[32..]);
            if matches!(self.services.last(), Some(4 | 6)) && fault == "pending" {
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
                    let mut frame = vec![0x20 | ((i as u8 + 1) & 15)];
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
    exercise(route, fault, Operation::Snapshot)
}

enum Operation {
    Snapshot,
    Archive,
    Extended,
}
fn prepare(route: Route, fault: &'static str, operation: Operation) -> (Peer, Mode) {
    let collecting = matches!(operation, Operation::Archive);
    let source = route.3;
    let vin = if route.1 > 0x7ff {
        "4C4D414D373338"
    } else {
        "4D463145343041"
    };
    let reference = format!(
        "(0.0) {source}#101462F19053414C\n(0.1) {source}#21{vin}\n(0.2) {source}#2241313233343536\n(0.3) {source}#075902AF132B2209\n"
    );
    let control = Arc::new(SurveyControl::default());
    let peer = Peer {
        collecting,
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
    let mode = match operation {
        Operation::Archive => {
            Mode::Archive(archive::plan_read(&reference, source).unwrap(), control)
        }
        Operation::Snapshot => Mode::Fault(
            snapshot::plan_read(&reference, source, "P132B-22").unwrap(),
            control,
            snapshot::Kind::Snapshot,
        ),
        Operation::Extended => Mode::Fault(
            snapshot::plan_read(&reference, source, "P132B-22").unwrap(),
            control,
            snapshot::Kind::Extended,
        ),
    };
    (peer, mode)
}

fn exercise(route: Route, fault: &'static str, operation: Operation) -> (String, String, Peer) {
    let (mut peer, mode) = prepare(route, fault, operation);
    let (note, log) = exchange(&mut peer, mode);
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

// These are checks of the read-only archive sequence. The peer never accepts
// an erase service, even after both rechecks agree.
fn complete_archive(route: Route, fault: &'static str, count: u32) -> (crate::Analysis, Peer) {
    let (note, log, peer) = exercise(route, fault, Operation::Archive);
    let annotated = crate::annotate_scan(log.clone(), note.clone(), "archive".into(), 2008);
    assert!(
        crate::capture::module_read::checked("archive", annotated).is_some(),
        "{fault} {note}"
    );
    assert!(!note.contains("Incomplete"), "{fault} {note}");
    let a = crate::analyze(log);
    assert_eq!((a.damaged, a.skipped), (0, 0), "{fault} {note}");
    assert_eq!(a.freeze_frames.len(), count as usize);
    assert_eq!(a.snapshot_coverage.len(), 1);
    let coverage = &a.snapshot_coverage[0];
    assert_eq!((coverage.listed, coverage.received), (count, count));
    assert!(coverage.verified, "{fault} {note}");
    (a, peer)
}

#[test]
fn archive_preserves_index_order_and_unfiltered_suffixes_across_routes() {
    for route in ROUTES {
        let (a, peer) = complete_archive(route, "pending", 3);
        assert_eq!(peer.services, [2, 3, 4, 4, 4, 3, 2]);
        assert_eq!(peer.records, [3, 2, 1]);
        let actual: Vec<_> = a
            .freeze_frames
            .iter()
            .map(|f| (f.code.as_str(), f.record))
            .collect();
        assert_eq!(actual, [("P132B-22", 3), ("P132B-23", 2), ("P132B-22", 1)]);
        assert_eq!(
            a.faults.len(),
            1,
            "The recheck must not double count faults"
        );
        assert_eq!(a.faults[0].code, "P132B-22");
        assert!(peer.pending.is_empty());
    }
}

#[test]
fn archive_allows_empty_index_reused_numbers_and_iso_tp_wraparound() {
    let (_, empty) = complete_archive(PCM, "empty", 0);
    assert_eq!(empty.services, [2, 3, 3, 2]);
    let (a, same) = complete_archive(PCM, "same number", 2);
    assert_eq!(same.records, [3, 3]);
    assert_ne!(a.freeze_frames[0].code, a.freeze_frames[1].code);
    let (_, maximum) = complete_archive(PCM, "maximum", 32);
    assert_eq!(maximum.records, (1..=32).collect::<Vec<u8>>());
    assert_eq!(maximum.services.len(), 36);
    assert!(maximum.services.ends_with(&[3, 2]));
}

fn failed_archive(fault: &'static str, sent: &[u8]) -> crate::Analysis {
    let (note, log, peer) = exercise(PCM, fault, Operation::Archive);
    assert!(note.contains("Incomplete"), "{fault} {note}");
    assert_eq!(peer.services, sent, "{fault} {note}");
    let a = crate::analyze(log);
    assert!(
        a.snapshot_coverage.iter().all(|c| !c.verified),
        "{fault} {note}"
    );
    a
}

#[test]
fn archive_validates_identity_and_entire_index_before_first_record() {
    for fault in [
        "different vehicle",
        "stop after vin",
        "negative",
        "silent",
        "sequence",
        "power loss",
    ] {
        failed_archive(fault, &[]);
    }
    for fault in ["negative faults", "stop after faults", "extra response"] {
        failed_archive(fault, &[2]);
    }
    for fault in [
        "negative index",
        "malformed index",
        "duplicate",
        "late duplicate",
        "wildcard",
        "late wildcard",
        "zero dtc",
        "oversize",
        "missing confirmation",
        "stop after index",
        "stop at power",
        "power after index",
    ] {
        failed_archive(fault, &[2, 3]);
    }
}

#[test]
fn archive_preserves_partial_evidence_on_errors_without_retry() {
    for fault in [
        "wrong code",
        "wrong record",
        "zero identifiers",
        "short record",
        "short identifier",
        "negative record",
        "lost continuation",
        "bad sequence",
        "stop after record",
        "power after record",
    ] {
        failed_archive(fault, &[2, 3, 4]);
    }
    let a = failed_archive("negative second", &[2, 3, 4, 4]);
    assert_eq!(a.freeze_frames.len(), 1);
    assert_eq!(a.freeze_frames[0].record, 3);
    assert_eq!(a.snapshot_coverage.len(), 1);
    let coverage = &a.snapshot_coverage[0];
    assert_eq!((coverage.listed, coverage.received), (3, 1));
}

#[test]
fn archive_requires_both_rechecks_including_status_mask_and_order() {
    for fault in ["index changed", "index reordered", "refused index recheck"] {
        let a = failed_archive(fault, &[2, 3, 4, 4, 4, 3]);
        assert_eq!(a.freeze_frames.len(), 3);
    }
    for fault in [
        "fault changed",
        "status changed",
        "mask changed",
        "refused fault recheck",
    ] {
        let a = failed_archive(fault, &[2, 3, 4, 4, 4, 3, 2]);
        assert_eq!(a.freeze_frames.len(), 3);
    }
}

fn check_extended(note: String, log: String, route: Route) {
    assert!(!note.contains("Incomplete"), "{note}");
    let tagged = crate::annotate_scan(
        log,
        note,
        "extended".into(),
        if route.1 > 0x7ff { 2008 } else { 2010 },
    );
    let a = crate::analyze(tagged.clone());
    assert_eq!(a.faults.len(), 1, "{tagged}");
    assert_eq!(a.extended_records.len(), 1);
    let r = &a.extended_records[0];
    assert!(r.matched && r.issue.is_empty(), "{}\n{tagged}", r.issue);
    assert_eq!((r.occurrences, r.test_now), (Some(2), Some(-128)));
    assert_eq!(r.source, route.3);
    assert!(snapshot::plan_read(&tagged, route.3, "P132B-22").is_ok());
}

#[test]
fn extended_checks_status_and_repeats_fault_list_on_all_routes() {
    for route in ROUTES {
        let (note, log, peer) = exercise(route, "pending", Operation::Extended);
        assert_eq!(peer.services, [2, 6, 2]);
        assert!(peer.pending.is_empty());
        check_extended(note, log, route);
    }
    for fault in ["unknown layout", "empty"] {
        let (note, log, peer) = exercise(PCM, fault, Operation::Extended);
        assert!(!note.contains("Incomplete"), "{note}");
        assert_eq!(peer.services, [2, 6, 2]);
        let a = crate::analyze(log);
        let row = &a.extended_records[0];
        assert!(row.matched && !row.issue.is_empty() && row.occurrences.is_none());
    }
}

#[test]
fn extended_withholds_flow_control_and_rejects_mismatches() {
    for (fault, sent) in [
        ("different vehicle", 0),
        ("silent", 0),
        ("stop after vin", 0),
        ("duplicate fault", 1),
        ("no faults", 1),
        ("extra response", 1),
        ("suffix changed", 1),
        ("negative faults", 1),
        ("stop after faults", 1),
        ("negative record", 2),
        ("wrong code", 2),
        ("record status", 2),
        ("oversize", 2),
        ("short record", 2),
        ("lost continuation", 2),
        ("bad sequence", 2),
        ("stop after record", 2),
        ("power after record", 2),
        ("fault changed", 3),
        ("status changed", 3),
        ("mask changed", 3),
        ("refused fault recheck", 3),
    ] {
        let (note, log, peer) = exercise(PCM, fault, Operation::Extended);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.services.len(), sent, "{fault} {note}");
        if matches!(fault, "wrong code" | "record status" | "oversize") {
            assert!(!peer.pending.is_empty(), "Unexpected CTS for {fault}");
        }
        let a = crate::analyze(crate::annotate_scan(log, note, "extended".into(), 2008));
        assert!(
            a.extended_records
                .iter()
                .all(|r| !r.matched && r.occurrences.is_none())
        );
    }
}

#[test]
fn extended_authorization_and_rechecked_inputs() {
    let source = PCM.3;
    let code = "P132B-22";
    let survey = include_str!("../../../tests/survey.log");
    for log in [
        survey,
        include_str!("../../../tests/fixtures/archive.log"),
        include_str!("../../../tests/fixtures/inspection.log"),
        include_str!("../../../tests/fixtures/extended.log"),
    ] {
        let msg = crate::extended_review(log.into(), source.into(), code.into());
        assert!(crate::snapshot_review(log.into(), source.into(), code.into()).contains("19 03"));
        assert!(
            msg.contains("19 06 13 2B 22 FF") && msg.contains("123456"),
            "{msg}"
        );
        assert!(snapshot::plan_read(log, source, "P132B-23").is_err());
        assert!(snapshot::plan_read(log, "hs0 18DAF118", code).is_err());
    }
    let first = survey.lines().take(4).collect::<Vec<_>>().join("\n");
    let repeated = format!("{first}\n(3) {source}#075902AF132B2209");
    let parsed = crate::analyze(repeated.clone());
    assert_eq!(
        (
            parsed.damaged,
            parsed.skipped,
            parsed.uds_sources[0].fault_reply_count
        ),
        (0, 0, 2)
    );
    assert!(targeted::plan_read(&repeated, source).is_ok());
    assert!(snapshot::plan_read(&repeated, source, code).is_err());
    for confirmed in [false, true] {
        let c = Arc::new(SurveyControl::default());
        if confirmed {
            c.stop();
        }
        let rejected = crate::extended_capture(
            survey.into(),
            source.into(),
            code.into(),
            false,
            confirmed,
            c,
        );
        assert!(
            rejected.log.is_empty()
                && rejected
                    .note
                    .contains(if confirmed { "Stopped" } else { "confirmation" })
        );
    }
}

#[test]
fn extended_virtual_serial() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(4)).unwrap();
    let (mut peer, mode) = prepare(PCM, "pending", Operation::Extended);
    let other = std::thread::spawn(move || {
        for _ in 0..50 {
            let mut h = [0; 4];
            tty.read_exact(&mut h).unwrap();
            let n = word(&h, 0);
            assert!((12..=48).contains(&n));
            assert_eq!(word(&h, 2), n ^ 0x51e6);
            let mut b = h.to_vec();
            b.resize(n as usize + 4, 0);
            tty.read_exact(&mut b[4..]).unwrap();
            peer.send(&b).unwrap();
            for chunk in peer.fake.queue.drain(..) {
                tty.write_all(&chunk).unwrap()
            }
            if word(&b, 8) == 5 {
                break;
            }
        }
        assert_eq!(peer.services, [2, 6, 2]);
        assert!(
            peer.fake.ops.ends_with(&[14, 12, 7, 5]),
            "{:?}",
            peer.fake.ops
        );
        tty
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, mode);
    drop(other.join().unwrap());
    check_extended(note, log, PCM);
}
