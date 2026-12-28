use super::*;
use crate::TimelineControl;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use timeline::Recorder;
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("rr-timeline-{}-{stamp}-{name}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        Self(root.join("capture"))
    }
    fn read(&self, i: u32) -> crate::Analysis {
        let file = self.0.join(format!("clip-{i:03}.csv"));
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.len() < 8388608);
        crate::inspect_log(text, true)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}
struct Peer {
    fake: Fake,
    control: Arc<TimelineControl>,
    injected: bool,
    filters: usize,
    fault: &'static str,
}
impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let node = word(b, 4);
        match word(b, 8) {
            6 => {
                assert_eq!(long(b, 16), 0x10000000);
                assert_eq!(long(b, 20), if node == CAN { 500000 } else { 125000 });
            }
            0x12 => assert_eq!((b[20], b[24]), if node == CAN { (6, 14) } else { (3, 11) }),
            13 => {
                assert_eq!(node, if self.filters < 2 { CAN } else { MS });
                assert_eq!(word(b, 20), if self.filters % 2 == 0 { 0 } else { 0x100 });
                assert_eq!(&b[22..], &[1, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
                self.filters += 1;
                if self.fault == "refused" && self.filters == 4 {
                    return Err("channel refused".into());
                }
            }
            0x100 | 0x109 | 3 | 5 | 7 | 12 | 14 => {}
            _ => panic!("Unexpected operation, including any bus transmission"),
        }
        let first = self.fake.queue.len();
        self.fake.send(b)?;
        if word(b, 8) == 13 {
            // Filter handle at offset 24 in the reply split into 13 byte transfers.
            self.fake.queue[first + 24 / 13][24 % 13] = self.filters as u8;
        }
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        if self.fake.queue.is_empty() && self.control.progress().ready {
            if self.injected {
                if self.fault == "power" {
                    self.fake.power_lost = true;
                }
                if self.fault == "disconnect" {
                    return Err("cable disconnected".into());
                }
                self.control.stop();
                return Ok(None);
            }
            self.injected = true;
            assert!(self.control.mark());
            assert!(self.control.take_review().is_none());
            if self.fault == "empty" {
                self.control.stop();
                return Ok(None);
            }
            let mut chunks = vec![];
            for (node, id) in [
                (CAN, 0x321),
                (MS, 0x18daf1ba),
                (CAN, 0x18daf110),
                (MS, 0x123),
            ] {
                chunks.extend(Fake::incoming(node, id, &[0x43, 1, 2]));
            }
            if self.fault == "load" {
                let frame = Fake::incoming(CAN, 0x321, &[0; 8]);
                for _ in 4..90001 {
                    chunks.extend_from_slice(&frame);
                }
            }
            if self.fault == "overflow" {
                chunks.extend(hex("1400f251000001050a000b0001000000190100001c0a5c00"));
            }
            if self.fault == "length" {
                chunks[24] = 5
            }
            self.fake.queue.extend(
                chunks
                    .chunks(if self.fault == "load" { 4096 } else { 13 })
                    .map(|s| s.to_vec()),
            );
        }
        self.fake.receive(t)
    }
}
fn run(name: &'static str, review: bool) -> (String, Peer, Folder) {
    run_bound(name, review.then_some(14))
}
fn run_bound(name: &'static str, request: Option<u64>) -> (String, Peer, Folder) {
    let dir = Folder::new(name);
    let control = Arc::new(TimelineControl::new());
    assert!(!control.enable_review(0));
    if let Some(id) = request {
        assert!(control.enable_review(id));
        assert!(!control.enable_review(15));
    }
    let r = Recorder::prepare(&dir.0, 15, control.clone()).unwrap();
    assert!(!control.enable_review(16));
    let mut peer = Peer {
        fake: Fake {
            fail_at: if name == "cleanup" { 7 } else { 0 },
            ..Default::default()
        },
        control,
        injected: false,
        filters: 0,
        fault: name,
    };
    let (note, log) = exchange(&mut peer, Mode::Timeline(r));
    assert!(log.is_empty());
    assert!(!peer.control.mark() && !peer.control.progress().ready);
    assert_eq!(
        peer.fake
            .requests
            .iter()
            .filter(|b| word(b, 8) == 7)
            .map(|b| word(b, 4))
            .collect::<Vec<_>>(),
        [MS, CAN]
    );
    assert_eq!(peer.fake.ops.last(), Some(&5));
    assert!(peer.control.take_review().is_none());
    (note, peer, dir)
}
#[test]
fn timeline_mixed() {
    let (note, peer, dir) = run("ok", false);
    peer.control.finish_review(true);
    assert!(peer.control.take_review().is_none());
    assert!(
        note.contains("Recording stopped") && !note.contains("Incomplete"),
        "{note}"
    );
    let p = peer.control.progress();
    assert_eq!((p.hs, p.ms, p.marks), (2, 2, 1));
    let handles = peer
        .fake
        .requests
        .iter()
        .filter(|b| word(b, 8) == 14)
        .map(|b| (word(b, 4), b[20]))
        .collect::<Vec<_>>();
    assert_eq!(handles, [(MS, 4), (MS, 3), (CAN, 2), (CAN, 1)]);
    let a = dir.read(1);
    assert_eq!(a.packets.len(), 4);
    assert_eq!(a.markers.len(), 1);
    assert_eq!(a.packets[0].source, "hs0 321");
    assert_eq!(a.packets[1].source, "ms0 18DAF1BA");
    assert_eq!(a.packets[2].source, "hs0 18DAF110");
    assert_eq!(a.packets[3].source, "ms0 123");
    assert_eq!(a.clip_status.as_deref(), Some("stopped"));
    assert!(
        crate::summary(&a)["obd_last_reported_counts"]
            .as_object()
            .unwrap()
            .is_empty()
    );
}
#[test]
fn timeline_errors() {
    for fault in ["refused", "overflow", "length", "disconnect"] {
        let (note, peer, dir) = run(fault, true);
        peer.control.finish_review(true);
        assert!(peer.control.take_review().is_none());
        assert!(note.contains("Incomplete session"), "{fault} {note}");
        let a = dir.read(1);
        assert_eq!(a.clip_status.as_deref(), Some("partial"));
        assert!(a.markers.iter().all(|m| m.compared == 0));
    }
}
#[test]
fn timeline_stop_after_preparation_sends_nothing() {
    let dir = Folder::new("startup-stop");
    let control = Arc::new(TimelineControl::new());
    assert!(control.enable_review(42));
    let recorder = Recorder::prepare(&dir.0, 15, control.clone()).unwrap();
    control.stop();
    let mut peer = Fake::default();
    let (note, log) = exchange(&mut peer, Mode::Timeline(recorder));
    assert!(
        note.contains("Stopped by operator") && log.is_empty(),
        "{note}"
    );
    assert!(peer.ops.is_empty() && control.take_review().is_none());
}

#[test]
fn timeline_approval_and_paths() {
    let dir = Folder::new("guards");
    let path = dir.0.to_string_lossy().to_string();
    let ctrl = Arc::new(TimelineControl::new());
    assert!(!ctrl.mark());
    assert!(crate::record_networks(path, 60, false, false, ctrl.clone()).contains("confirmation"));
    assert!(Recorder::prepare(&dir.0, 61, ctrl.clone()).is_err());
    ctrl.stop();
    assert!(!ctrl.enable_review(18));
    assert!(Recorder::prepare(&dir.0, 60, ctrl).is_err());
    assert!(!dir.0.exists());
    let first = Arc::new(TimelineControl::new());
    let _r = Recorder::prepare(&dir.0, 60, first.clone()).unwrap();
    assert!(Recorder::prepare(&dir.0.join("other"), 60, first).is_err());
    assert!(Recorder::prepare(&dir.0, 60, Default::default()).is_err());
    assert_eq!(
        dir.0.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn timeline_rotation() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let home = std::env::temp_dir().join(format!("rr-rotation-{}", std::process::id()));
    std::fs::create_dir(&home).unwrap();
    let relay = crate::bridge::AppRelay::new();
    assert_eq!(relay.start(home.display().to_string()), "");
    let mut socket = UnixStream::connect(home.join(".rr-diagnostics/v1.sock")).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    socket.write_all(b"T1234").unwrap();
    let request = relay.poll().unwrap();
    assert!(request.timeline && !request.shared);
    let (note, peer, dir) = run_bound("load", Some(request.id));
    assert!(
        note.contains("2 clips") && !note.contains("Incomplete"),
        "{note}"
    );
    let progress = peer.control.progress();
    assert_eq!((progress.hs, progress.ms), (89999, 2));
    let first = dir.read(1);
    let last = dir.read(2);
    assert_eq!(first.clip_status.as_deref(), Some("next"));
    assert_eq!(last.clip_status.as_deref(), Some("stopped"));
    assert_eq!((first.packets.len(), last.packets.len()), (90000, 1));
    assert_eq!(first.damaged + last.damaged, 0);
    assert!(last.packets[0].time >= first.packets.last().unwrap().time);
    let path1 = dir.0.join("clip-001.csv");
    let path2 = dir.0.join("clip-002.csv");
    let start = std::fs::read_to_string(&path1).unwrap();
    let end = std::fs::read_to_string(&path2).unwrap();
    let (body, footer) = start.trim_end().rsplit_once('\n').unwrap();
    assert!(footer.ends_with(",,end,next,,"));
    let (header, tail) = end.split_once('\n').unwrap();
    assert_eq!(header, crate::capture::timeline::HEADER);
    let expected = format!("{body}\n{tail}");

    // Replacing and deleting clips cannot substitute operator-approved bytes.
    std::fs::write(path1, "changed").unwrap();
    std::fs::remove_file(path2).unwrap();
    peer.control.finish_review(true);
    let review = peer.control.take_review().unwrap();
    assert_eq!(review.id, request.id);
    let info = review.info();
    assert_eq!((info.hs, info.ms, info.clips, info.marks), (89999, 2, 2, 1));
    assert_eq!(info.status, "stopped");
    assert_eq!(info.elapsed_ms, progress.elapsed_ms);
    assert!(review.bytes.as_slice() == expected.as_bytes());
    assert!(peer.control.take_review().is_none());
    assert!(!peer.control.enable_review(17));
    assert!(!relay.share_timeline(request.id, false, review.clone()));
    assert!(relay.share_timeline(request.id, true, review));
    let mut header = [0; 5];
    socket.read_exact(&mut header).unwrap();
    assert_eq!(header[0], 1);
    assert_eq!(header[1..], (expected.len() as u32).to_be_bytes());
    let mut bytes = vec![0; expected.len()];
    socket.read_exact(&mut bytes).unwrap();
    assert!(bytes == expected.as_bytes());
    let analysis =
        crate::capture::timeline::recording(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(analysis.packets.len(), 90001);
    assert_eq!(analysis.markers.len(), 1);
    relay.stop();
    assert_eq!(socket.read(&mut [0]).unwrap(), 0);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn timeline_review_needs_clean_completion() {
    for fault in ["empty", "cleanup", "power", "report", "usb"] {
        let (note, peer, _dir) = run(fault, true);
        match fault {
            "empty" => assert!(note.contains("0 received frames")),
            "cleanup" => assert!(note.contains("Cleanup incomplete")),
            "power" => assert!(note.contains("Incomplete session")),
            "report" => assert!(note.contains("Recording stopped")),
            "usb" => peer.control.discard_review(),
            _ => unreachable!(),
        }
        peer.control.finish_review(fault != "report");
        assert!(peer.control.take_review().is_none(), "{fault}");
    }
}
