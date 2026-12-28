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
                if self.fault == "disconnect" {
                    return Err("cable disconnected".into());
                }
                self.control.stop();
                return Ok(None);
            }
            self.injected = true;
            assert!(self.control.mark());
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
fn run(name: &'static str) -> (String, Peer, Folder) {
    let dir = Folder::new(name);
    let control = Arc::new(TimelineControl::new());
    let r = Recorder::prepare(&dir.0, 15, control.clone()).unwrap();
    let mut peer = Peer {
        fake: Fake::default(),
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
    (note, peer, dir)
}
#[test]
fn timeline_mixed() {
    let (note, peer, dir) = run("ok");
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
        let (note, _, dir) = run(fault);
        assert!(note.contains("Incomplete session"), "{fault} {note}");
        let a = dir.read(1);
        assert_eq!(a.clip_status.as_deref(), Some("partial"));
        assert!(a.markers.iter().all(|m| m.compared == 0));
    }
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
    let (note, peer, dir) = run("load");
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
}
