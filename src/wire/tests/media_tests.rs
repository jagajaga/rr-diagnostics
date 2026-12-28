//! Synthetic media network. This tests the electrical MS-CAN route only.
//! Keep the script independent of the route planner and of the Swift review.
use super::*;
use std::sync::Arc;

const ROUTES: [(&str, u32, u32); 11] = [
    ("ACM", 0x727, 0x72f),
    ("AAM", 0x7a4, 0x7ac),
    ("APIM", 0x7d0, 0x7d8),
    ("DABM", 0x7d6, 0x7de),
    ("DACMC", 0x7d5, 0x7dd),
    ("FEM", 0x784, 0x78c),
    ("REM", 0x771, 0x779),
    ("SRM", 0x782, 0x78a),
    ("TEL", 0x781, 0x789),
    ("TVM", 0x707, 0x70f),
    ("CDP", 0x770, 0x778),
];

const VIN_READ: [u8; 8] = [3, 0x22, 0xf1, 0x90, 0, 0, 0, 0];
const FAULT_READ: [u8; 8] = [3, 0x19, 2, 0xaf, 0, 0, 0, 0];
const CONTINUE: [u8; 8] = [0x30, 0, 0, 0, 0, 0, 0, 0];
const ID: &[u8] = b"\x62\xf1\x90SALMF1E40AA123456";
const CLEAR_LIST: &[u8] = &[0x59, 2, 0xaf];
const ONE: &[u8] = &[0x59, 2, 0xaf, 0x9a, 0x11, 0x13, 0x2f];

struct Step {
    request: [u8; 8],
    frames: Vec<Vec<u8>>,
}

#[derive(Default)]
struct Peer {
    adapter: Fake,
    control: Arc<SurveyControl>,
    routes: VecDeque<VecDeque<Step>>,
    active: bool,
    reached: usize,
    stamp: u32,
    interrupt: &'static str,
}

impl Peer {
    // None prohibits a fault request. Some(&[]) permits it but no reply follows.
    fn module(&mut self, vin: &[u8], faults: Option<&[u8]>) {
        let mut steps = VecDeque::new();
        let mut read = |request, data: &[u8]| {
            if data.len() <= 7 {
                let mut frames = vec![];
                if !data.is_empty() {
                    let mut first = vec![data.len() as u8];
                    first.extend(data);
                    frames.push(first);
                }
                steps.push_back(Step { request, frames });
            } else {
                let mut first = vec![0x10, data.len() as u8];
                first.extend(&data[..6]);
                steps.push_back(Step {
                    request,
                    frames: vec![first],
                });
                let frames = data[6..]
                    .chunks(7)
                    .enumerate()
                    .map(|(i, part)| {
                        let mut frame = vec![0x21 + i as u8];
                        frame.extend(part);
                        frame
                    })
                    .collect();
                steps.push_back(Step {
                    request: CONTINUE,
                    frames,
                });
            }
        };
        read(VIN_READ, vin);
        if let Some(data) = faults {
            read(FAULT_READ, data);
        }
        self.routes.push_back(steps);
    }

    fn finished(&self) {
        assert!(!self.active && self.routes.is_empty());
        assert_eq!(self.control.progress() as usize, self.reached);
        assert!(self.adapter.ops.ends_with(&[7, 5]));
        for op in [6, 0x12, 7] {
            assert_eq!(self.adapter.ops.iter().filter(|&&v| v == op).count(), 1);
        }
    }

    fn run(&mut self, year: u16, engine: &str, complete: bool) -> (String, String) {
        let mode = Mode::Media(year, engine.into(), self.control.clone());
        let (note, log) = exchange(self, mode);
        assert_eq!(!note.contains("Incomplete session"), complete, "{note}");
        if complete {
            assert!(self.adapter.ops.ends_with(&[14, 12, 7, 5]));
        }
        self.finished();
        let saved = crate::annotate_scan(log, note.clone(), "media".into(), year);
        (note, saved)
    }
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let op = word(b, 8);
        if matches!(op, 6 | 7 | 8 | 13 | 14 | 0x12) {
            assert_eq!(word(b, 4), MS);
        }
        match op {
            6 => assert_eq!(b[16..], hex("0000000048e80100")), // 11-bit, 125 kbit/s
            0x12 => assert_eq!(b[16..], hex("01000000030000000b000000")),
            13 => {
                assert!(!self.active && !self.routes.is_empty(), "unexpected filter");
                let (_, _, rx) = ROUTES[self.reached];
                assert_eq!(b[16..28], hex("0000000000000104000007ff"));
                assert_eq!(b[28..], rx.to_be_bytes());
                self.reached += 1;
                self.active = true;
            }
            14 => {
                assert!(self.active);
                assert!(self.routes.pop_front().unwrap().is_empty(), "omitted read");
                self.active = false;
            }
            8 => {
                assert!(self.active);
                let (name, tx, rx) = ROUTES[self.reached - 1];
                assert_eq!((long(b, 16), long(b, 24)), (0, 12));
                assert_eq!(b[28..32], tx.to_be_bytes());
                let step = self
                    .routes
                    .front_mut()
                    .unwrap()
                    .pop_front()
                    .expect("unapproved request");
                assert_eq!(b[32..], step.request, "unexpected request at {name}");
                let mut ack = hex("1800fe510000011508800b000100000000010000f0085c0000000000");
                let mut done = hex("1400f251000001150a000b0001000000060100001c0a5c00");
                for part in [&mut ack, &mut done] {
                    part[10..12].copy_from_slice(&b[10..12]);
                }
                ack.extend(done);
                for frame in step.frames {
                    let mut packet = Fake::incoming(MS, rx, &frame);
                    self.stamp += 10_000;
                    packet[20..24].copy_from_slice(&self.stamp.to_le_bytes());
                    ack.extend(packet);
                }
                if self.routes.len() == 1 && self.routes[0].is_empty() {
                    match self.interrupt {
                        "stop" => self.control.stop(),
                        "power" => self.adapter.power_lost = true,
                        "extra" => ack.extend(Fake::incoming(MS, rx, &[3, 0x7f, 0x19, 0x31])),
                        _ => {}
                    }
                }
                self.adapter
                    .queue
                    .extend(ack.chunks(13).map(|p| p.to_vec()));
                return Ok(());
            }
            _ => {}
        }
        self.adapter.send(b)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.adapter.receive(timeout)
    }
}

#[test]
fn media_years_and_confirmation_are_separate_from_survey() {
    for year in 2002..=2013 {
        let routes = crate::media_routes(year);
        if !(2010..=2012).contains(&year) {
            assert!(routes.is_empty());
            continue;
        }
        assert_eq!(routes.len(), ROUTES.len());
        let survey = crate::survey_routes(year);
        assert_eq!(survey.len(), 16);
        for (r, (name, tx, rx)) in routes.iter().zip(ROUTES) {
            assert_eq!(r.module, name);
            assert_eq!(r.request_id, format!("{tx:X}"));
            assert_eq!(r.source, format!("ms0 {rx:X}"));
            assert_eq!(survey.iter().any(|s| s.source == r.source), name == "ACM");
        }
    }
    for serial in [false, true] {
        let control = Arc::new(SurveyControl::default());
        let call = |year, engine: &str, confirmed| {
            crate::media_capture(year, engine.into(), serial, confirmed, control.clone())
        };
        let denied = call(2010, "5.0 V8 SC", false);
        assert!(denied.log.is_empty() && denied.note.contains("confirmation"));
        // Even a broken profile guard must never reach actual USB in this test.
        control.stop();
        let cancelled = call(2010, "5.0 V8 SC", true);
        assert!(cancelled.log.is_empty() && cancelled.note.contains("Stopped by operator"));
        for (year, engine) in [(2008, "3.6 TDV8"), (2009, "3.6 TDV8"), (2010, "unknown")] {
            let refused = call(year, engine, true);
            assert!(refused.log.is_empty() && !refused.note.contains("Stopped by operator"));
        }
    }
}

#[test]
fn media_requires_gateway_vin_and_local_identity() {
    for vin in [
        &[][..],
        &[0x7f, 0x22, 0x31],
        &[0x7f, 0x22, 0x78],
        b"\x62\xf1\x90SALLMAM738A123456",
        b"\x62\xf1\x90SALMF1E40BA123456",
        b"\x62\xf1\x90SALmF1E40AA123456",
        b"\x62\xf1\x90SALMF1E40AA12345",
    ] {
        let mut p = Peer::default();
        p.module(vin, None);
        if vin.len() == 19 {
            // Unexpected first frame length. Flow control must be withheld.
            p.routes[0].truncate(1);
        }
        p.run(2010, "5.0 V8 SC", false);
    }
    let mut p = Peer::default();
    p.module(ID, None);
    p.run(2010, "3.6 TDV8", false);

    let mut p = Peer::default();
    p.module(ID, Some(ONE));
    p.module(b"\x62\xf1\x90SALMF1E40AA123457", None);
    let (_, log) = p.run(2010, "5.0 V8 SC", false);
    let a = crate::analyze(log);
    assert_eq!(a.faults.len(), 1);
    assert!(a.uds_sources.iter().all(|r| r.module_candidate.is_none()));
    let outcome = a.scan_outcome.unwrap();
    assert!(outcome.incomplete);
    assert_eq!(outcome.routes_not_reached.len(), 9);
    assert_eq!(outcome.routes_not_reached[0], "ms0 7D8");
}

#[test]
fn media_mixed_responses_and_optional_routes() {
    let mut p = Peer::default();
    p.module(ID, Some(CLEAR_LIST));
    p.module(ID, Some(ONE));
    p.module(&[0x7f, 0x22, 0x31], None);
    p.module(&[], None);
    p.module(ID, Some(&[]));
    p.module(ID, Some(&[0x7f, 0x19, 0x31]));
    for _ in 6..ROUTES.len() {
        p.module(ID, Some(CLEAR_LIST));
    }
    p.routes[1][2].frames.insert(0, hex("037f1978"));
    let (_, log) = p.run(2010, "5.0 V8 SC", true);
    // This scan must not expand the set of permitted targeted commands.
    assert!(crate::archive_review(log.clone(), "ms0 7AC".into()).is_empty());
    let a = crate::analyze(log);
    assert_eq!((a.damaged, a.skipped, a.vins.len()), (0, 0, 1));
    assert_eq!(a.faults.len(), 1);
    assert_eq!(a.faults[0].code, "B1A11-13");
    assert!(a.module_parts.is_empty() && a.freeze_frames.is_empty());
    assert_eq!(a.uds_sources.len(), 10);
    for (name, _, rx) in ROUTES {
        let row = a
            .uds_sources
            .iter()
            .find(|r| r.source == format!("ms0 {rx:X}"));
        if name == "DABM" {
            assert!(row.is_none());
            continue;
        }
        let row = row.unwrap();
        if name == "APIM" {
            assert!(!row.vin_reply && row.module_candidate.is_none());
        } else {
            assert_eq!(row.module_candidate.as_deref(), Some(name));
        }
        assert_eq!(
            row.last_record_count,
            match name {
                "AAM" => Some(1),
                "APIM" | "DACMC" | "FEM" => None,
                _ => Some(0),
            }
        );
    }
    let outcome = a.scan_outcome.unwrap();
    assert_eq!(outcome.operation, "media");
    assert!(!outcome.incomplete && outcome.routes_not_reached.is_empty());
    assert_eq!(outcome.unanswered_windows, 2);
    assert_eq!(outcome.survey_fault_reads_skipped, ["ms0 7D8", "ms0 7DE"]);
}

#[test]
fn media_invalid_lists_and_interruptions_block_next_request() {
    for fault in [
        "5902af0000002f",         // missing DTC
        "5902af9a111310",         // unavailable status
        "5902af9a11132f9a111309", // repeated DTC
        "5902af9a1113",           // short record
        "7f1978",                 // pending without final response
    ] {
        let mut p = Peer::default();
        p.module(ID, Some(CLEAR_LIST));
        p.module(ID, Some(&hex(fault)));
        p.run(2010, "5.0 V8 SC", false);
    }
    for interrupt in ["stop", "power", "extra"] {
        let mut p = Peer {
            interrupt,
            ..Default::default()
        };
        p.module(ID, Some(CLEAR_LIST));
        p.module(ID, None);
        let (_, log) = p.run(2010, "5.0 V8 SC", false);
        let outcome = crate::analyze(log).scan_outcome.unwrap();
        assert_eq!(outcome.operator_stop, interrupt == "stop");
        assert!(outcome.incomplete && !outcome.cleanup_uncertain);
    }
}

#[test]
fn media_native_serial_stream() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read as _, Write as _};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(5)).unwrap();
    let mut peer = Peer::default();
    for _ in ROUTES {
        peer.module(ID, Some(ONE));
    }
    let mode = Mode::Media(2010, "5.0 V8 SC".into(), peer.control.clone());
    let handler = std::thread::spawn(move || {
        for _ in 0..180 {
            let mut header = [0; 4];
            tty.read_exact(&mut header).unwrap();
            let n = word(&header, 0);
            assert!((12..=48).contains(&n));
            assert_eq!(word(&header, 2), n ^ 0x51e6);
            let mut command = header.to_vec();
            command.resize(usize::from(n) + 4, 0);
            tty.read_exact(&mut command[4..]).unwrap();
            peer.send(&command).unwrap();
            for chunk in peer.adapter.queue.drain(..) {
                tty.write_all(&chunk).unwrap();
            }
            if word(&command, 8) == 5 {
                break;
            }
        }
        peer.finished();
        tty
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, mode);
    drop(handler.join().unwrap());
    assert!(!note.contains("Incomplete session"), "{note}");
    let tagged = crate::annotate_scan(log, note, "media".into(), 2010);
    assert!(crate::capture::media_log(&tagged));
    let a = crate::analyze(tagged);
    assert_eq!(a.uds_sources.len(), ROUTES.len());
    assert_eq!(a.faults.len(), ROUTES.len());
    assert_eq!(a.scan_outcome.unwrap().operation, "media");
}
