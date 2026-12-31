//! Scripted adapter and two buses. The expected filters and permitted
//! requests are independent of survey::plan and the production encoder.
use super::*;
use std::sync::Arc;

const VIN: [u8; 8] = [3, 0x22, 0xf1, 0x90, 0, 0, 0, 0];
const FAULTS: [u8; 8] = [3, 0x19, 2, 0xaf, 0, 0, 0, 0];
const CTS: [u8; 8] = [0x30, 0, 0, 0, 0, 0, 0, 0];
const EMPTY: &[u8] = &[0x59, 2, 0x7f];
const ONE: &[u8] = &[0x59, 2, 0xaf, 0x13, 0x2b, 0x22, 9];
const UNSUPPORTED: &[u8] = &[0x7f, 0x22, 0x31];

fn identity(year: u16) -> Vec<u8> {
    let mut payload = vec![0x62, 0xf1, 0x90];
    payload.extend(if year == 2008 {
        b"SALLMAM738A123456"
    } else {
        b"SALMF1E40AA123456"
    });
    payload
}

#[derive(Default)]
struct Window {
    bus: u16,
    tx: u32,
    rx: u32,
    steps: VecDeque<([u8; 8], Vec<Vec<u8>>)>,
}

impl Window {
    fn read(&mut self, request: [u8; 8], response: &[u8], pending: bool) {
        let mut frames = Vec::new();
        if pending {
            frames.push(vec![3, 0x7f, request[1], 0x78]);
        }
        match response.len() {
            0 => {}
            n @ 1..=7 => {
                let mut frame = vec![n as u8];
                frame.extend(response);
                frames.push(frame);
            }
            n => {
                let mut frame = vec![0x10, n as u8];
                frame.extend(&response[..6]);
                frames.push(frame);
                self.steps.push_back((request, frames));
                let rest = response[6..]
                    .chunks(7)
                    .enumerate()
                    .map(|(i, part)| {
                        let mut frame = vec![0x21 + i as u8];
                        frame.extend(part);
                        frame
                    })
                    .collect();
                self.steps.push_back((CTS, rest));
                return;
            }
        }
        self.steps.push_back((request, frames));
    }
}

struct Peer {
    fake: Fake,
    control: Arc<SurveyControl>,
    year: u16,
    windows: VecDeque<Window>,
    active: bool,
    stamp: u32,
    interrupt: &'static str,
}

impl Peer {
    fn new(year: u16) -> Self {
        let (hs, ms): (&[u32], &[u32]) = match year {
            2008 => (
                &[
                    0x2a, 0x10, 0x18, 0x19, 0x1a, 0x1c, 0x20, 0x2b, 0x32, 0x58, 0x5a, 0x60, 0x70,
                ],
                &[0x80, 0x6d, 0x99, 0x9c, 0xba, 0xc0, 0xda],
            ),
            2010 => (
                &[
                    0x756, 0x7e0, 0x720, 0x737, 0x760, 0x761, 0x765, 0x792, 0x795, 0x7d3, 0x7e1,
                ],
                &[0x727, 0x705, 0x766, 0x776, 0x785],
            ),
            _ => unreachable!(),
        };
        // One VIN window at each anchor first. Revisit those addresses
        // in order for the fault list, with no second VIN request.
        let windows = [(CAN, &hs[..2]), (CAN, hs), (MS, ms)]
            .into_iter()
            .flat_map(|(bus, ids)| {
                ids.iter().map(move |&id| {
                    let (tx, rx) = if year == 2008 {
                        (0x18da00f1 | (id << 8), 0x18daf100 | id)
                    } else {
                        (id, id + 8)
                    };
                    Window {
                        bus,
                        tx,
                        rx,
                        ..Default::default()
                    }
                })
            })
            .collect();
        Self {
            fake: Fake::default(),
            control: Arc::new(SurveyControl::default()),
            year,
            windows,
            active: false,
            stamp: 1_000_000,
            interrupt: "",
        }
    }
    fn mode(&self) -> Mode {
        Mode::Address(
            self.year,
            if self.year == 2008 {
                "3.6 TDV8"
            } else {
                "5.0 V8 SC"
            }
            .into(),
            self.control.clone(),
        )
    }
    fn finish(self, (note, log): (String, String), complete: bool) -> crate::Analysis {
        assert!(!self.active && self.windows.is_empty(), "{note}");
        assert!(self.fake.ops.ends_with(&[7, 5]), "{note}");
        assert_eq!(note.contains("Incomplete session"), !complete, "{note}");
        let tagged = crate::annotate_scan(log, note.clone(), "address".into(), self.year);
        assert_eq!(
            crate::address_log(tagged.clone()),
            complete,
            "{note}\n{tagged}"
        );
        let analysis = crate::analyze(tagged);
        if complete {
            let count = if self.year == 2008 { 20 } else { 16 };
            let channels: Vec<_> = self
                .fake
                .requests
                .iter()
                .filter(|b| matches!(word(b, 8), 6 | 7))
                .map(|b| (word(b, 4), word(b, 8)))
                .collect();
            assert_eq!(channels, [(CAN, 6), (CAN, 7), (MS, 6), (MS, 7)]);
            assert_eq!(self.control.progress() as usize, count);
            assert_eq!(analysis.address_results.len(), count);
            assert_eq!(
                (analysis.skipped, analysis.damaged, analysis.vins.len()),
                (0, 0, 1)
            );
            assert!(analysis.module_parts.is_empty() && analysis.freeze_frames.is_empty());
        } else {
            assert!(analysis.address_results.is_empty());
        }
        analysis
    }
    fn run(mut self, complete: bool) -> crate::Analysis {
        let mode = self.mode();
        let result = exchange(&mut self, mode);
        self.finish(result, complete)
    }
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let node = word(b, 4);
        match word(b, 8) {
            6 => {
                assert!(!self.active);
                assert_eq!(long(b, 16), if self.year == 2008 { 256 } else { 0 });
                assert_eq!(long(b, 20), if node == CAN { 500_000 } else { 125_000 });
            }
            0x12 => {
                let pins = if node == CAN { (6, 14) } else { (3, 11) };
                assert_eq!((b[20], b[24]), pins);
            }
            13 => {
                assert!(!self.active);
                let w = self.windows.front().expect("unapproved filter");
                assert_eq!(node, w.bus);
                assert_eq!(
                    &b[24..28],
                    if self.year == 2008 {
                        &[0x1f, 0xff, 0xff, 0xff]
                    } else {
                        &[0, 0, 7, 0xff]
                    }
                );
                assert_eq!(b[28..32], w.rx.to_be_bytes());
                self.active = true;
            }
            14 => {
                assert!(self.active);
                self.active = false;
                let w = self.windows.pop_front().unwrap();
                assert_eq!(node, w.bus);
                assert!(w.steps.is_empty(), "missing request on {:X}", w.tx);
            }
            8 => {
                assert!(self.active);
                let last = self.windows.len() == 1;
                let w = self.windows.front_mut().unwrap();
                assert_eq!(node, w.bus);
                assert_eq!(long(b, 16), if self.year == 2008 { 256 } else { 0 });
                assert_eq!(long(b, 24), 12);
                assert_eq!(b[28..32], w.tx.to_be_bytes());
                let (expected, frames) = w.steps.pop_front().expect("extra diagnostic request");
                assert_eq!(&b[32..], &expected, "wrong request to {:X}", w.tx);
                let mut reply = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
                let mut done = hex("1400f251000001050a000b0001000000060100001c0a5c00");
                for part in [&mut reply, &mut done] {
                    part[6..8].copy_from_slice(&node.to_le_bytes());
                    part[10..12].copy_from_slice(&b[10..12]);
                }
                reply.extend(done);
                for frame in frames {
                    self.stamp += 10_000;
                    let mut packet = Fake::incoming(node, w.rx, &frame);
                    packet[20..24].copy_from_slice(&self.stamp.to_le_bytes());
                    reply.extend(packet);
                }
                if last && w.steps.is_empty() {
                    match self.interrupt {
                        "stop" => self.control.stop(),
                        "power" => self.fake.power_lost = true,
                        "duplicate" => {
                            reply.extend(Fake::incoming(node, w.rx, &[3, 0x59, 2, 0xaf]))
                        }
                        _ => {}
                    }
                }
                self.fake.queue.extend(reply.chunks(13).map(<[u8]>::to_vec));
                return Ok(());
            }
            _ => {}
        }
        self.fake.send(b)
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(t)
    }
}

#[test]
fn address_scan_separates_identity_from_fault_responses() {
    for year in [2008, 2010] {
        let mut p = Peer::new(year);
        p.windows[0].read(VIN, UNSUPPORTED, false);
        p.windows[1].read(VIN, &identity(year), true);
        for (i, w) in p.windows.iter_mut().skip(2).enumerate() {
            match i {
                0 => w.read(FAULTS, ONE, false),
                1 => w.read(FAULTS, EMPTY, false),
                2 => {
                    w.read(VIN, &[], false);
                    w.read(FAULTS, &hex("59027f18060028c1590068"), true);
                }
                3 => {
                    w.read(VIN, &hex("7f2211"), false);
                    w.read(FAULTS, &hex("7f1931"), false);
                }
                4 => w.read(VIN, &hex("7f2222"), false),
                5 => {
                    w.read(VIN, UNSUPPORTED, false);
                    w.read(FAULTS, &[], false);
                }
                6 => {
                    w.read(VIN, &[], false);
                    w.read(FAULTS, &[], false);
                }
                _ => {
                    w.read(VIN, &identity(year), false);
                    w.read(FAULTS, EMPTY, false);
                }
            }
        }
        let a = p.run(true);
        assert_eq!(a.faults.len(), 3);
        for (r, expected) in a.address_results.iter().zip([
            ("refused", "records", Some(1)),
            ("matched", "empty", Some(0)),
            ("silent", "records", Some(2)),
            ("refused", "refused", None),
            ("refused", "skipped", None),
            ("refused", "silent", None),
            ("silent", "silent", None),
        ]) {
            assert_eq!(
                (r.identity.as_str(), r.fault_response.as_str(), r.records),
                expected
            );
        }
        let unverified = &a.address_results[2];
        assert_eq!(
            unverified.source,
            if year == 2008 {
                "hs0 18DAF118"
            } else {
                "hs0 728"
            }
        );
        let source = a
            .uds_sources
            .iter()
            .find(|s| s.source == unverified.source)
            .unwrap();
        assert!(!source.vin_reply && source.module_candidate.is_none());
        assert_eq!(unverified.module, if year == 2008 { "TCM" } else { "IPC" });
        assert_eq!(a.scan_outcome.unwrap().unanswered_windows, 4);
    }
}

#[test]
fn address_scan_stops_before_unapproved_queries() {
    let valid = identity(2008);
    let mut changed = valid.clone();
    *changed.last_mut().unwrap() = b'7';
    for (first, second) in [
        (UNSUPPORTED, &[][..]),
        (&[][..], UNSUPPORTED),
        (&valid[..], &changed[..]),
        (&valid[..], &identity(2010)[..]),
    ] {
        let mut p = Peer::new(2008);
        p.windows.truncate(2);
        p.windows[0].read(VIN, first, false);
        p.windows[1].read(VIN, second, false);
        p.run(false);
    }
    for case in [
        "stop",
        "power",
        "duplicate",
        "different vehicle",
        "wrong service",
        "invalid refusal",
        "pending timeout",
        "invalid status",
        "duplicate code",
    ] {
        let mut p = Peer::new(2008);
        p.windows.truncate(5);
        p.windows[0].read(VIN, &valid, false);
        p.windows[1].read(VIN, &valid, false);
        p.windows[2].read(FAULTS, EMPTY, false);
        p.windows[3].read(FAULTS, EMPTY, false);
        let w = &mut p.windows[4];
        if case == "different vehicle" {
            w.read(VIN, &changed, false);
        } else {
            w.read(VIN, UNSUPPORTED, false);
            match case {
                "invalid status" => w.read(FAULTS, &hex("5902af132b2210"), false),
                "duplicate code" => w.read(FAULTS, &hex("5902af132b2209132b2208"), false),
                "invalid refusal" => w.read(FAULTS, &hex("7f1900"), false),
                "wrong service" => w.read(FAULTS, &hex("7f2231"), false),
                "pending timeout" => w.read(FAULTS, &[], true),
                _ => p.interrupt = case,
            }
        }
        p.run(false);
    }
}

#[test]
fn address_scan_2008_native_serial() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let mut peer = Peer::new(2008);
    peer.windows[0].read(VIN, &identity(2008), false);
    peer.windows[1].read(VIN, UNSUPPORTED, false);
    for (i, w) in peer.windows.iter_mut().skip(2).enumerate() {
        if i >= 2 {
            w.read(VIN, UNSUPPORTED, false);
        }
        w.read(FAULTS, if w.bus == CAN { EMPTY } else { ONE }, false);
    }
    let mode = peer.mode();
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(5)).unwrap();
    let handler = std::thread::spawn(move || {
        for _ in 0..200 {
            let mut h = [0; 4];
            tty.read_exact(&mut h).unwrap();
            let n = word(&h, 0);
            assert!((12..=48).contains(&n));
            assert_eq!(word(&h, 2), n ^ 0x51e6);
            let mut bytes = h.to_vec();
            bytes.resize(n as usize + 4, 0);
            tty.read_exact(&mut bytes[4..]).unwrap();
            peer.send(&bytes).unwrap();
            for chunk in peer.fake.queue.drain(..) {
                tty.write_all(&chunk).unwrap();
            }
            if word(&bytes, 8) == 5 {
                break;
            }
        }
        (peer, tty)
    });
    let result = crate::mongoose::serial_survey_test(host, mode);
    let (peer, tty) = handler.join().unwrap();
    drop(tty);
    let a = peer.finish(result, true);
    assert_eq!(a.faults.len(), 7);
    assert_eq!(
        a.address_results
            .iter()
            .filter(|r| r.identity == "matched")
            .count(),
        1
    );
    assert!(a.faults.iter().all(|f| f.source.starts_with("ms0 ")));
}

// Real L319 read responses only. Both VINs, all ISO-TP framing and timing,
// and silence on four unmatched MS routes are synthetic. No external
// request bytes, module assignments or arbitrary routes reach the peer.
#[test]
#[ignore = "Requires the public Discovery 4 read evidence via RR_D4_SESSION"]
fn address_scan_replays_overlapping_discovery4_read_responses() {
    let path = std::env::var("RR_D4_SESSION").unwrap();
    let data: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(data["metadata"]["vehicle_program"], "L319");
    assert_eq!(data["metadata"]["model_year"], 2010);
    let exchanges = data["exchanges"].as_array().unwrap();
    let mut p = Peer::new(2010);
    p.windows[0].read(VIN, UNSUPPORTED, false);
    p.windows[1].read(VIN, &identity(2010), false);
    let mut captured = vec![];
    let mut pending = 0;
    for (i, w) in p.windows.iter_mut().skip(2).enumerate() {
        if i >= 2 {
            w.read(VIN, UNSUPPORTED, false);
        }
        let bus = if w.bus == CAN { "hs-can" } else { "ms-can" };
        let matches = exchanges
            .iter()
            .filter(|x| {
                x["order"].as_u64().unwrap() >= 4
                    && x["kind"] == "read_fault_codes"
                    && x["request"] == "19 02 AF"
                    && x["route"] == bus
                    && x["request_id"] == format!("0x{:X}", w.tx)
                    && x["response_id"] == format!("0x{:X}", w.rx)
            })
            .collect::<Vec<_>>();
        let row = match matches.as_slice() {
            [] => {
                assert_eq!(w.bus, MS);
                w.read(FAULTS, &[], false);
                continue;
            }
            [row] => row,
            _ => panic!("ambiguous read"),
        };
        let response = row["response"]
            .as_str()
            .map(|s| hex(&s.replace(' ', "")))
            .unwrap_or_default();
        assert!(response.is_empty() || response.starts_with(&[0x59, 2]));
        let n = row["pending_responses"].as_u64().unwrap();
        assert!(n <= 1);
        pending += n;
        w.read(FAULTS, &response, n == 1);
        captured.push((i, response));
    }
    assert_eq!((captured.len(), pending), (12, 3));
    let a = p.run(true);
    assert_eq!(a.faults.len(), 3);
    for (i, bytes) in captured {
        let r = &a.address_results[i];
        if bytes.is_empty() {
            assert_eq!(r.fault_response, "silent");
            assert!(r.records.is_none());
        } else {
            assert_eq!(r.records, Some(((bytes.len() - 3) / 4) as u32));
            assert!(
                a.packets
                    .iter()
                    .any(|q| q.source == r.source && q.bytes == bytes)
            );
        }
    }
}

#[test]
fn address_scan_requires_confirmation_and_a_supported_profile() {
    for (year, engine, confirmed, reason) in [
        (2008, "3.6 TDV8", false, "confirmation"),
        (2006, "3.6 TDV8", true, "No CAN survey"),
        (2008, "5.0 V8 SC", true, "No CAN survey"),
        (2008, "3.6 TDV8", true, "Stopped"),
    ] {
        let control = Arc::new(SurveyControl::default());
        control.stop();
        let reply = crate::address_capture(year, engine.into(), false, confirmed, control);
        assert!(
            reply.log.is_empty() && reply.note.contains(reason),
            "{}",
            reply.note
        );
    }
}

#[test]
fn address_scan_remembers_an_anchor_refusal_until_the_fault_pass() {
    let mut p = Peer::new(2008);
    p.windows[0].read(VIN, &[0x7f, 0x22, 0x33], false);
    p.windows[1].read(VIN, &identity(2008), false);
    // The PBM filter is installed on the fault pass. Its NRC precludes
    // any further message to it, despite the matching PCM VIN.
    for (i, w) in p.windows.iter_mut().skip(2).enumerate() {
        if i == 0 {
            continue;
        }
        if i >= 2 {
            w.read(VIN, &[0x7f, 0x22, 0x33], false);
        } else {
            w.read(FAULTS, EMPTY, false);
        }
    }
    let a = p.run(true);
    assert_eq!(a.scan_outcome.unwrap().survey_fault_reads_skipped.len(), 19);
    assert_eq!(a.address_results[0].fault_response, "skipped");
    assert_eq!(a.address_results[1].fault_response, "empty");
}

fn padded_vin() -> Vec<u8> {
    let mut reply = identity(2008);
    reply.extend([0; 7]);
    reply
}

#[test]
fn padded_vin_complete_fourth_frame_needed_for_same_vehicle() {
    let mut peer = Peer::new(2008);
    for (i, w) in peer.windows.iter_mut().enumerate() {
        if i < 2 || i >= 4 {
            let extended = matches!(w.rx, 0x18daf12b | 0x18daf160 | 0x18daf180);
            let vin = if extended {
                padded_vin()
            } else {
                identity(2008)
            };
            w.read(VIN, &vin, false);
        }
        if i >= 2 {
            w.read(FAULTS, EMPTY, false);
        }
    }
    let mode = peer.mode();
    let (note, log) = exchange(&mut peer, mode);
    assert_eq!(log.matches("#101B62F19053414C").count(), 3);
    assert_eq!(log.matches("#2300000000000000").count(), 3);
    let raw = crate::inspect_log(log.clone(), true);
    assert!(raw.vins.is_empty() && raw.padded_vins == 0);
    assert_eq!(
        raw.packets
            .iter()
            .filter(|p| p.bytes == [0x23, 0, 0, 0, 0, 0, 0, 0])
            .count(),
        3
    );
    let decoded = peer.finish((note, log), true);
    assert_eq!(decoded.padded_vins, 3);
    assert_eq!(decoded.vins, ["SALLMAM738A123456"]);
    assert_eq!(
        decoded
            .packets
            .iter()
            .filter(|p| p.bytes == identity(2008))
            .count(),
        20
    );
    assert!(
        decoded
            .address_results
            .iter()
            .all(|r| r.identity == "matched")
    );
}

#[test]
fn padded_vin_never_authorizes_a_read_with_a_bad_reply() {
    for case in [
        "other route",
        "wrong size",
        "wrong prefix",
        "missing",
        "sequence",
        "nonzero",
        "lowercase",
        "other vehicle",
        "other year",
    ] {
        let mut peer = Peer::new(2008);
        let last = if case == "other route" { 4 } else { 9 };
        peer.windows.truncate(last + 1);
        for (i, w) in peer.windows.iter_mut().take(last).enumerate() {
            if i < 2 || i >= 4 {
                w.read(VIN, &identity(2008), false);
            }
            if i >= 2 {
                w.read(FAULTS, EMPTY, false);
            }
        }
        let w = &mut peer.windows[last];
        let mut data = padded_vin();
        match case {
            "wrong size" => data.push(0),
            "wrong prefix" => data[3] = b'X',
            "nonzero" => data[26] = 1,
            "lowercase" => data[6] = b'l',
            "other vehicle" => data[19] = b'7',
            "other year" => data[..20].copy_from_slice(&identity(2010)),
            _ => {}
        }
        w.read(VIN, &data, false);
        let no_flow = matches!(case, "other route" | "wrong prefix" | "wrong size");
        let frames = &mut w.steps.back_mut().unwrap().1;
        match case {
            "missing" => frames.truncate(2),
            "sequence" => frames[2][0] = 0x24,
            _ if no_flow => {
                w.steps.pop_back();
            }
            _ => {}
        }
        // The peer fails if the driver sends a flow control not explicitly
        // listed here, a fault request to this route or another filter.
        let a = peer.run(false);
        if case == "other vehicle" {
            assert_eq!(a.vins.len(), 2);
        } else {
            assert_eq!(a.vins.len(), 1);
            assert_eq!(a.padded_vins, 0, "{case}");
        }
    }
}

#[test]
fn padded_vin_import_checks_source_year_and_every_tail_byte() {
    let body = "(1.0) ms0 18DAF180#101B62F19053414C\n(1.1) ms0 18DAF180#214C4D414D373338\n(1.2) ms0 18DAF180#2241313233343536\n(1.3) ms0 18DAF180#2300000000000000\n";
    for code in ["37", "38", "39"] {
        let a = crate::analyze(body.replace("373338", &format!("3733{code}")));
        assert_eq!(a.padded_vins, 1);
        assert_eq!(a.packets[0].bytes.len(), 20);
        assert_eq!(a.uds_sources[0].module_candidate.as_deref(), Some("ACM"));
    }
    for other in [
        body.replace("ms0", "hs0"),
        body.replace("18DAF180", "72F"),
        body.replace("62F190", "490201"),
        body.replace("373338", "373336"),
        body.replace("101B", "101A"),
        body.replace("101B", "101C"),
        body.replace("#2300000000000000", "#23000000000000"),
        body.replace("214C", "216C"),
        body.replace("214C", "2149"),
        body.replace("214C", "2100"),
    ] {
        let a = crate::analyze(other);
        assert!(a.vins.is_empty() && a.padded_vins == 0);
    }
    for i in 0..7 {
        let mut tail = [0; 7];
        tail[i] = 0x20;
        let other = body.replace(
            "#2300000000000000",
            &format!("#23{}", crate::gateway::hex(&tail)),
        );
        let a = crate::analyze(other);
        assert!(a.vins.is_empty() && a.padded_vins == 0 && a.skipped == 1);
        assert_eq!(&a.packets[0].bytes[20..], &tail);
    }
}

#[test]
fn survey_2008_diesel_after_busy_and_silent_opening() {
    let mut peer = Peer::new(2008);
    peer.windows.drain(..2);
    let mut id = identity(2008);
    id.extend([0; 7]);
    for w in &mut peer.windows {
        match w.rx {
            0x18daf12a => w.read(VIN, &[0x7f, 0x22, 0x21], false),
            0x18daf12b | 0x18daf160 | 0x18daf180 => {
                w.read(VIN, &id, w.rx == 0x18daf160);
                w.read(FAULTS, ONE, false);
            }
            0x18daf1c0 => w.read(VIN, UNSUPPORTED, false),
            _ => w.read(VIN, &[], false),
        }
    }
    let control = peer.control.clone();
    let (note, log) = exchange(
        &mut peer,
        Mode::Survey(2008, "3.6 TDV8".into(), control.clone()),
    );
    assert!(
        note.contains("3 VIN matches · 3 fault replies · 3 records"),
        "{note}"
    );
    assert!(peer.windows.is_empty());
    assert_eq!(control.progress(), 20);
    let activity = control.recent_routes();
    assert_eq!(activity.len(), 3);
    assert_eq!(activity[0], "TPM · MS 18DADAF1 · VIN · No reply");
    assert_eq!(activity[1], "VIM · MS 18DAC0F1 · VIN · Refused (31)");
    let a = crate::analyze(crate::annotate_scan(log, note, "survey".into(), 2008));
    assert_eq!((a.padded_vins, a.vins.len(), a.faults.len()), (3, 1, 3));
    assert_eq!(a.scan_outcome.unwrap().survey_fault_reads_skipped.len(), 17);
}

#[test]
fn strategy_matches_cluster_before_three_software_reads() {
    for year in [2008, 2010] {
        let mut p = Peer::new(2008);
        p.windows.clear();
        let mut id = vec![0x62, 0xf1, 0x88];
        id.extend(b"ID123");
        id.resize(27, 0);
        for addr in [0x60u32, 0x10, 0x18, 0x20] {
            let mut w = Window {
                bus: CAN,
                tx: 0x18da00f1 | (addr << 8),
                rx: 0x18daf100 | addr,
                ..Default::default()
            };
            if addr == 0x60 {
                let mut vin = identity(year);
                if year == 2008 {
                    vin.extend([0; 7]);
                }
                w.read(VIN, &vin, false);
            } else {
                w.read(
                    [3, 0x22, 0xf1, 0x88, 0, 0, 0, 0],
                    match addr {
                        0x10 => &id,
                        0x18 => &[],
                        _ => UNSUPPORTED,
                    },
                    false,
                );
            }
            p.windows.push_back(w);
            if year != 2008 {
                break;
            }
        }
        let c = p.control.clone();
        let r = protocol::strategy(&mut p, &c, || Ok(()));
        assert!(p.windows.is_empty() && !p.active, "{}", r.note);
        if year == 2008 {
            for s in ["F188 returned", "No reply", "Refused (31)"] {
                assert!(r.note.contains(s), "{}", r.note);
            }
            let a = crate::inspect_log(r.log, false);
            assert_eq!(a.module_parts.len(), 1, "{:?}", a.events);
            assert!(
                a.events
                    .iter()
                    .any(|e| e.contains("TCM") && e.contains("No reply"))
            );
            assert!(!a.truncated && a.skipped == 0 && a.damaged == 0);
            assert!(a.faults.is_empty());
        } else {
            assert!(r.note.contains("does not match"), "{}", r.note);
        }
    }
}

#[test]
fn strategy_wrong_software_length_withholds_flow_control() {
    let mut p = Peer::new(2008);
    p.windows.clear();
    let mut ipc = Window {
        bus: CAN,
        tx: 0x18da60f1,
        rx: 0x18daf160,
        ..Default::default()
    };
    ipc.read(VIN, &identity(2008), false);
    p.windows.push_back(ipc);
    let mut pcm = Window {
        bus: CAN,
        tx: 0x18da10f1,
        rx: 0x18daf110,
        ..Default::default()
    };
    pcm.steps.push_back((
        [3, 0x22, 0xf1, 0x88, 0, 0, 0, 0],
        vec![vec![0x10, 26, 0x62, 0xf1, 0x88, 1, 2, 3]],
    ));
    p.windows.push_back(pcm);
    let c = p.control.clone();
    let r = protocol::strategy(&mut p, &c, || Ok(()));
    assert!(r.note.contains("Flow control withheld"), "{}", r.note);
    assert!(p.windows.is_empty() && !p.active);
    assert!(crate::inspect_log(r.log, false).truncated);
}

fn backup_vin_peer(cluster: &[u8], suspension: Option<&[u8]>) -> Peer {
    let mut p = Peer::new(2008);
    p.windows[0].read(VIN, &[0x7f, 0x22, 0x21], false);
    p.windows[1].read(VIN, &[], false);
    for (i, (id, data)) in [(0x60u32, Some(cluster)), (0x2b, suspension)]
        .into_iter()
        .enumerate()
    {
        let Some(data) = data else { break };
        let mut w = Window {
            bus: CAN,
            tx: 0x18da00f1 | (id << 8),
            rx: 0x18daf100 | id,
            ..Default::default()
        };
        w.read(VIN, data, id == 0x60 && !data.is_empty());
        p.windows.insert(i + 2, w);
    }
    p
}

fn diesel_peer() -> Peer {
    let vin = padded_vin();
    let mut p = backup_vin_peer(&vin, Some(&vin));
    for w in p.windows.iter_mut().skip(4) {
        match w.rx {
            0x18daf12a => continue,
            0x18daf110 | 0x18daf12b | 0x18daf160 => {}
            0x18daf180 => w.read(VIN, &vin, false),
            0x18daf1c0 => w.read(VIN, UNSUPPORTED, false),
            _ => w.read(VIN, &[], false),
        };
        let response = match w.rx {
            0x18daf12b => hex("5902ff132b2220"),
            0x18daf160 => hex("59027fc111112f"),
            0x18daf180 => hex("5902fbe001112b"),
            0x18daf1c0 => hex("59027f9811872ec1528728f0026228"),
            _ => vec![],
        };
        w.read(FAULTS, &response, w.rx == 0x18daf1c0);
    }
    p
}

#[test]
fn address_scan_2008_dual_vin_after_busy_uses_each_route_once() {
    let mut p = diesel_peer();
    let mode = p.mode();
    let (note, log) = exchange(&mut p, mode);
    assert!(
        note.contains("4 fault lists · 1 without a local VIN"),
        "{note}"
    );
    let tagged = crate::annotate_scan(log.clone(), note.clone(), "address".into(), 2008);
    assert!(crate::address_log(tagged.clone()), "{tagged}");
    for invalid in [
        tagged.replace("18DAF160", "18DAF12B"),
        tagged.replace("037F2221", "037F2231"),
        tagged
            .lines()
            .filter(|l| !l.contains("18DAF12B#10"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!crate::address_log(invalid));
    }
    let a = p.finish((note, log), true);
    assert_eq!((a.padded_vins, a.faults.len()), (3, 6));
    assert_eq!(a.address_results[0].fault_response, "skipped");
    for module in ["PCM", "VDM", "TCM"] {
        let r = a
            .address_results
            .iter()
            .find(|r| r.module == module)
            .unwrap();
        assert_eq!(r.fault_response, "silent");
        assert_eq!(r.records, None);
    }
    let vim = a
        .address_results
        .iter()
        .find(|r| r.module == "VIM")
        .unwrap();
    assert_eq!((vim.identity.as_str(), vim.records), ("refused", Some(3)));
}

#[test]
fn address_scan_2008_both_backup_vins_must_match_before_faults() {
    let vin = padded_vin();
    let mut changed = vin.clone();
    changed[19] = b'7';
    for (a, b) in [
        (&[][..], None),
        (UNSUPPORTED, None),
        (&vin[..], Some(&[][..])),
        (&vin, Some(&changed[..])),
    ] {
        let mut p = backup_vin_peer(a, b);
        p.windows.truncate(if b.is_none() { 3 } else { 4 });
        p.run(false);
    }
}

#[test]
fn automatic_cable_waits_for_power_and_matching_car() {
    let mut bare = Fake {
        power_lost: true,
        ..Default::default()
    };
    assert_eq!(auto_power(&mut bare).unwrap(), 0);
    assert!(!bare.ops.contains(&6) && !bare.ops.contains(&8));
    for (mv, ok) in [
        (0, false),
        (11499, false),
        (11500, true),
        (15500, true),
        (15501, false),
        (36264, false),
    ] {
        assert_eq!(auto_range(mv), ok);
    }
    let mut wrong = Fake {
        fw_bad: true,
        ..Default::default()
    };
    assert!(auto_power(&mut wrong).is_err());
    assert!(!wrong.ops.contains(&12));
    let mut p = diesel_peer();
    let (note, _) = listen::automatic_addresses(
        &mut p,
        &SurveyControl::default(),
        "SALLMAM738A999999",
        || true,
    );
    assert!(note.contains("differs from the broadcast"), "{note}");
    assert_eq!(p.windows.len(), 20);
    assert!(!p.active && p.fake.ops.ends_with(&[14, 7]));
    let mut fake = Fake::default();
    let cancel = SurveyControl::default();
    cancel.stop();
    let r = listen::automatic(&mut fake, &cancel, &SurveyControl::default(), || true);
    assert!(r.log.is_empty() && fake.ops.is_empty() && !r.retry);
}

struct Drive {
    peer: Peer,
    passive: bool,
    competitor: bool,
}
impl Pipe for Drive {
    fn needs_echo(&self) -> bool {
        false
    }
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        if !self.passive {
            return self.peer.send(b);
        }
        let op = word(b, 8);
        assert!(matches!(op, 0x109 | 12 | 6 | 18 | 13 | 14 | 7));
        if op == 6 {
            assert_eq!(long(b, 16), 0x10000100);
        }
        self.peer.fake.send(b)?;
        if op == 13 && !self.competitor {
            let mut r: Vec<u8> = self.peer.fake.queue.drain(..).flatten().collect();
            r.truncate(28);
            let mut data = [0u8; 196];
            data[3..20].copy_from_slice(b"SALLMAM738A123456");
            for i in 0..60 {
                let mut bytes = [0; 8];
                let pos = i % 28;
                bytes[0] = pos as u8 + 1;
                bytes[1..].copy_from_slice(&data[pos * 7..pos * 7 + 7]);
                let mut row = Fake::incoming(CAN, 0x17d1fff0, &bytes);
                row[20..24].copy_from_slice(&(250000u32 * i as u32).to_le_bytes());
                r.extend(row);
            }
            self.peer.fake.queue.push_back(r);
        }
        if op == 7 {
            self.passive = false;
        }
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        let v = self.peer.receive(t)?;
        if v.is_none() && self.passive {
            std::thread::sleep(t);
        }
        Ok(v)
    }
}
#[test]
fn automatic_foreground_cycle() {
    for competitor in [true, false] {
        let mut d = Drive {
            peer: diesel_peer(),
            passive: true,
            competitor,
        };
        let watch = SurveyControl::default();
        let scan = SurveyControl::default();
        let r = listen::automatic(&mut d, &watch, &scan, || true);
        assert!(!d.passive && !r.retry && !d.peer.fake.ops.iter().any(|op| matches!(op, 3 | 5)));
        if competitor {
            assert!(
                r.log.is_empty() && r.note.contains("other testers"),
                "{}",
                r.note
            );
            assert!(d.peer.windows.len() > 20);
        } else {
            assert_eq!(watch.progress(), 17, "{}", r.note);
            assert_eq!(scan.progress(), 20, "{}", r.note);
            assert!(crate::address_log(r.log.clone()), "{}", r.note);
            let a = crate::analyze(r.log);
            assert_eq!(a.faults.len(), 6);
            assert!(d.peer.windows.is_empty());
        }
    }
}
#[test]
fn three_faults_match_cluster_then_exact_routes() {
    for year in [2008, 2010] {
        let mut p = Peer::new(2008);
        p.windows.clear();
        for addr in [0x60u32, 0x10, 0x18, 0x20] {
            let mut w = Window {
                bus: CAN,
                tx: 0x18da00f1 | (addr << 8),
                rx: 0x18daf100 | addr,
                ..Default::default()
            };
            if addr == 0x60 {
                let mut vin = identity(year);
                if year == 2008 {
                    vin.extend([0; 7]);
                }
                w.read(VIN, &vin, false);
            } else {
                w.read(
                    FAULTS,
                    match addr {
                        0x10 => ONE,
                        0x18 => EMPTY,
                        _ => &[0x7f, 0x19, 0x31],
                    },
                    false,
                );
            }
            p.windows.push_back(w);
            if year != 2008 {
                break;
            }
        }
        let c = p.control.clone();
        let r = protocol::three_systems(&mut p, &c, || Ok(()), true);
        assert!(p.windows.is_empty() && !p.active, "{}", r.note);
        if year == 2008 {
            for s in ["1 records", "0 records", "Refused (31)"] {
                assert!(r.note.contains(s), "{}", r.note);
            }
            assert_eq!(crate::analyze(r.log).faults.len(), 1);
        } else {
            assert!(r.note.contains("does not match"));
        }
    }
}

#[test]
fn powered_diesel_continues_after_padded_pbm_and_ambiguous_engine_records() {
    let mut peer = Peer::new(2008);
    let pcm = hex("5902ff0000002d0000002d0101016c0202026c0303032d03030368");
    assert!(!crate::capture::archive::valid_faults(&pcm));
    for (i, w) in peer.windows.iter_mut().enumerate() {
        if i == 5 {
            let mut empty = vec![0x62, 0xf1, 0x90];
            empty.extend([32; 17]);
            empty.extend([0; 7]);
            w.read(VIN, &empty, false);
        } else if i == 14 {
            let mut prefix = vec![0x62, 0xf1, 0x90, 83, 65, 76, 76];
            prefix.resize(27, 0);
            w.read(VIN, &prefix, false);
        } else if i < 2 || i >= 4 {
            w.read(VIN, &padded_vin(), i == 0);
        }
        if i >= 2 {
            w.read(FAULTS, if i == 3 { &pcm } else { EMPTY }, false);
        }
    }
    let scan = peer.control.clone();
    let (note, log) = listen::automatic_addresses(&mut peer, &scan, "SALLMAM738A123456", || true);
    let a = crate::analyze(log);
    assert_eq!(a.address_results.len(), 20, "{note}");
    assert_eq!(a.address_results[1].records, Some(6));
    assert_eq!(
        a.faults.iter().map(|f| f.code.as_str()).collect::<Vec<_>>(),
        ["P0101-01", "P0202-02", "P0303-03", "P0303-03"]
    );
    assert_eq!(a.padded_vins, 18);
    assert_eq!(a.address_results[12].identity, "partial");
    assert_eq!(a.address_results[3].identity, "blank");
    assert!(peer.windows.is_empty());
    assert!(!crate::capture::address::pcm_records(
        2008,
        "3.6 TDV8",
        "hs0 18DAF118",
        &pcm
    ));
    assert!(!crate::capture::address::pcm_records(
        2008,
        "3.6 TDV8",
        "hs0 18DAF110",
        &hex("5902ff00000040")
    ));
}

#[test]
fn inventory_exact_index_and_parts() {
    for mismatch in [true, false] {
        let mut peer = Peer::new(2008);
        let mut win = peer.windows.remove(1).unwrap();
        win.read(VIN, &padded_vin(), false);
        if !mismatch {
            let index = &[0x59, 3, 0x12, 0x3a, 0x22, 0x10];
            win.read([2, 0x19, 3, 0, 0, 0, 0, 0], index, false);
            win.read(
                [6, 0x19, 4, 0x12, 0x3a, 0x22, 0x10, 0],
                &[0x59, 4, 0x12, 0x3a, 0x22, 0x2d, 0x10, 1, 0xdd, 0x02, 48],
                false,
            );
            win.read([2, 0x19, 3, 0, 0, 0, 0, 0], index, false);
            for id in [0x11, 0x91, 0x12, 0x13, 0x88, 0x24] {
                win.read([3, 0x22, 0xf1, id, 0, 0, 0, 0], UNSUPPORTED, false);
            }
        }
        peer.windows.clear();
        peer.windows.push_back(win);
        let c = peer.control.clone();
        let req = targeted::Request {
            vin: if mismatch {
                "SALLMAM738A999999"
            } else {
                "SALLMAM738A123456"
            }
            .to_owned(),
            route: survey::plan(2008)[1],
            year: 2008,
        };
        let v = inventory::inventory(&mut peer, &c, || Ok(()), &req);
        assert!(peer.windows.is_empty());
        assert!(
            v.note.contains(if mismatch {
                "VIN mismatch"
            } else {
                "Received 1 of 1"
            }),
            "{}",
            v.note
        );
    }
}
