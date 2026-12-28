//! Concurrent listen-only experiment. Two independent CAN resources share
//! one USB stream. Never send bus data or flow control on this path.
use super::*;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{BufWriter, Write as IoWrite};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};

const CLIP_FRAMES: u32 = 90000;
use crate::capture::timeline::MAX_FRAMES;
#[derive(Default)]
struct Clock {
    start: Option<Instant>,
    marks: Vec<u64>,
    elapsed: u64,
}
#[derive(Clone, uniffi::Record)]
pub struct TimelineInfo {
    pub hs: u32,
    pub ms: u32,
    pub marks: u32,
    pub elapsed_ms: u64,
    pub clips: u32,
    pub status: String,
}

#[derive(uniffi::Object)]
pub struct TimelineReview {
    pub(crate) id: u64,
    pub(crate) bytes: Arc<Vec<u8>>,
    pub(crate) info: TimelineInfo,
}

#[uniffi::export]
impl TimelineReview {
    pub fn info(&self) -> TimelineInfo {
        self.info.clone()
    }
}

// One lock orders opt-in, preparation and handoff. The recorder owns the
// buffer while both buses are active, so frame reception never takes this lock.
#[derive(Default)]
enum Review {
    #[default]
    Idle,
    Enabled(u64),
    Recording,
    Pending(Arc<TimelineReview>),
    Closed(Arc<TimelineReview>),
    Ready(Arc<TimelineReview>),
    Finished,
}

#[derive(Default, uniffi::Object)]
pub struct TimelineControl {
    review: Mutex<Review>,
    stopped: AtomicBool,
    hs: AtomicU32,
    ms: AtomicU32,
    clock: Mutex<Clock>,
}
#[derive(uniffi::Record)]
pub struct TimelineProgress {
    pub hs: u32,
    pub ms: u32,
    pub elapsed_ms: u64,
    pub marks: u32,
    pub ready: bool,
}
impl Clock {
    fn time(&self) -> u64 {
        self.start
            .map(|s| s.elapsed().as_micros() as u64)
            .unwrap_or(self.elapsed)
    }
}
#[uniffi::export]
impl TimelineControl {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn enable_review(&self, id: u64) -> bool {
        let mut state = self.review.lock().unwrap();
        if id == 0 || self.stopped.load(Ordering::Acquire) || !matches!(*state, Review::Idle) {
            return false;
        }
        *state = Review::Enabled(id);
        true
    }
    pub fn take_review(&self) -> Option<Arc<TimelineReview>> {
        let mut state = self.review.lock().unwrap();
        let Review::Ready(review) = &*state else {
            return None;
        };
        let review = review.clone();
        *state = Review::Finished;
        Some(review)
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release)
    }
    pub fn mark(&self) -> bool {
        let mut c = self.clock.lock().unwrap();
        if self.stopped.load(Ordering::Acquire) || c.start.is_none() || c.marks.len() >= 64 {
            return false;
        }
        let us = c.time();
        c.marks.push(us);
        true
    }
    pub fn progress(&self) -> TimelineProgress {
        let c = self.clock.lock().unwrap();
        TimelineProgress {
            hs: self.hs.load(Ordering::Relaxed),
            ms: self.ms.load(Ordering::Relaxed),
            elapsed_ms: c.time() / 1000,
            marks: c.marks.len() as u32,
            ready: c.start.is_some() && !self.stopped.load(Ordering::Acquire),
        }
    }
}
impl TimelineControl {
    fn begin_recording(&self) -> Result<Option<u64>, String> {
        let mut state = self.review.lock().unwrap();
        if self.stopped.load(Ordering::Acquire) {
            return Err("Start a fresh recording".into());
        }
        let request = match *state {
            Review::Idle => None,
            Review::Enabled(id) => Some(id),
            _ => return Err("Start a fresh recording".into()),
        };
        *state = Review::Recording;
        Ok(request)
    }

    pub(crate) fn discard_review(&self) {
        *self.review.lock().unwrap() = Review::Finished;
    }

    // Only make the review visible after the channel and transport have
    // closed and the session report has been saved successfully.
    pub(crate) fn finish_review(&self, report_ok: bool) {
        let mut state = self.review.lock().unwrap();
        if let Review::Closed(review) = std::mem::replace(&mut *state, Review::Finished)
            && report_ok
        {
            *state = Review::Ready(review);
        }
    }
}

// The memory copy receives only the rows accepted by the file writer.
// Rotation headers and "next" footers go directly to the disk clips.
// No path is ever reopened to obtain data for sharing.
struct Output {
    file: BufWriter<File>,
    mirror: Option<(u64, Vec<u8>)>,
    mirror_failed: bool,
}
impl IoWrite for Output {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let n = self.file.write(data)?;
        if let Some((_, bytes)) = &mut self.mirror {
            if n > crate::bridge::TIMELINE_LIMIT.saturating_sub(bytes.len())
                || bytes.try_reserve(n).is_err()
            {
                self.mirror = None;
                self.mirror_failed = true;
            } else {
                bytes.extend_from_slice(&data[..n]);
            }
        }
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
pub(crate) struct Recorder {
    control: Arc<TimelineControl>,
    folder: PathBuf,
    writer: Output,
    duration: Duration,
    clip: u32,
    frames: u32,
    written: usize,
    last_flush: u64,
    active: bool,
    setup_frames: usize,
    clip_frames: u32,
}
fn error(e: std::io::Error) -> String {
    format!("Recording file error · {e}")
}
fn create(path: &Path) -> Result<File, String> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(error)
}
fn clip(dir: &Path, n: u32) -> Result<BufWriter<File>, String> {
    let mut out = BufWriter::new(create(&dir.join(format!("clip-{n:03}.csv")))?);
    writeln!(out, "{}", crate::capture::timeline::HEADER).map_err(error)?;
    out.flush().map_err(error)?;
    Ok(out)
}
pub(crate) fn report(dir: &Path, note: &str) -> Result<(), String> {
    let mut f = create(&dir.join("session.txt"))?;
    writeln!(
        f,
        "RR Diagnostics · experimental listen-only recording\n{note}"
    )
    .map_err(error)?;
    f.sync_all().map_err(error)
}
impl Recorder {
    pub(super) fn check_startup(&self) -> Result<(), String> {
        if self.control.stopped.load(Ordering::Acquire) {
            return Err("Stopped by operator".into());
        }
        Ok(())
    }

    pub(crate) fn control(&self) -> Arc<TimelineControl> {
        self.control.clone()
    }
    pub(super) fn finish_channels(&self, success: bool) {
        let mut state = self.control.review.lock().unwrap();
        if let Review::Pending(review) = std::mem::replace(&mut *state, Review::Finished)
            && success
        {
            *state = Review::Closed(review);
        }
    }

    pub(crate) fn prepare(
        folder: &Path,
        seconds: u16,
        control: Arc<TimelineControl>,
    ) -> Result<Box<Self>, String> {
        if !matches!(seconds, 15 | 60 | 180) || !folder.is_absolute() {
            return Err("Select 15, 60 or 180 seconds and a new recording folder".into());
        }
        let request = control.begin_recording()?;
        DirBuilder::new()
            .mode(0o700)
            .create(folder)
            .map_err(error)?;
        Ok(Box::new(Self {
            control,
            folder: folder.into(),
            writer: Output {
                file: clip(folder, 1)?,
                mirror: request.map(|id| {
                    let mut bytes = Vec::with_capacity(4096);
                    writeln!(bytes, "{}", crate::capture::timeline::HEADER).unwrap();
                    (id, bytes)
                }),
                mirror_failed: false,
            },
            duration: Duration::from_secs(seconds.into()),
            clip: 1,
            frames: 0,
            written: 0,
            last_flush: 0,
            active: false,
            setup_frames: 0,
            clip_frames: CLIP_FRAMES,
        }))
    }
    fn begin(&mut self, journal: &mut String) -> Result<Instant, String> {
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        let start = Instant::now();
        self.control.clock.lock().unwrap().start = Some(start);
        self.active = true;
        writeln!(journal,"Both channels configured · host start {} µs since Unix epoch · {} setup frames excluded. Hardware timing and completeness unverified.",epoch.as_micros(),self.setup_frames).unwrap();
        Ok(start + self.duration)
    }
    // Serialize the marker and next receive timestamp under the same lock.
    fn stamp(&mut self, finish: bool) -> Result<u64, String> {
        let mut clock = self.control.clock.lock().unwrap();
        let now = clock.time();
        if finish {
            clock.elapsed = now;
            clock.start = None;
            self.active = false
        }
        while self.written < clock.marks.len() {
            let t = clock.marks[self.written];
            writeln!(self.writer, "{t},,mark,{},,", self.written + 1).map_err(error)?;
            self.written += 1;
        }
        drop(clock);
        if now - self.last_flush >= 1_000_000 {
            self.writer.flush().map_err(error)?;
            self.last_flush = now;
        }
        Ok(now)
    }
    fn end(&mut self, status: &str) -> Result<(), String> {
        let t = self.stamp(true)?;
        writeln!(self.writer, "{t},,end,{status},,").map_err(error)?;
        self.writer.flush().map_err(error)?;
        self.writer.file.get_ref().sync_all().map_err(error)
    }
    fn frame(&mut self, b: &[u8]) -> Result<(), String> {
        if !self.active {
            self.setup_frames += 1;
            return Ok(());
        }
        if !(28..=36).contains(&b.len()) || word(b, 20) as usize != b.len() - 24 {
            return Err("Malformed raw CAN data length".into());
        }
        let status = long(b, 12);
        let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
        let ext = status & 0x100 != 0;
        if status & 0xc0000001 != 0 || id > if ext { 0x1fffffff } else { 0x7ff } {
            return Err(format!(
                "Unexpected CAN status {status:08X} or identifier {id:X}"
            ));
        }
        let width = if ext { 8 } else { 3 };
        let now = self.stamp(false)?;
        if self.frames == self.clip_frames {
            writeln!(self.writer.file, "{now},,end,next,,").map_err(error)?;
            self.writer.flush().map_err(error)?;
            self.writer.file = clip(&self.folder, self.clip + 1)?;
            self.clip += 1;
            self.frames = 0;
        }
        let (bus, count) = if word(b, 2) == CAN {
            ("hs0", &self.control.hs)
        } else {
            ("ms0", &self.control.ms)
        };
        write!(
            self.writer,
            "{now},{},{bus},{id:0width$X},{status:08X},",
            long(b, 16)
        )
        .map_err(error)?;
        for x in &b[28..] {
            write!(self.writer, "{x:02X}").map_err(error)?
        }
        writeln!(self.writer).map_err(error)?;
        count.fetch_add(1, Ordering::Relaxed);
        self.frames += 1;
        Ok(())
    }
}
impl<T: Pipe> Link<'_, T> {
    pub(super) fn observe(&mut self, b: &[u8]) -> Result<(), String> {
        let node = word(b, 2);
        if word(b, 0) != 0 || !matches!(node, CAN | MS) {
            return Err("Unrecognized recording source".into());
        }
        match word(b, 4) {
            9 => {
                let r = self.recorder.as_mut().unwrap();
                r.frame(b)?;
                if r.active {
                    self.count += 1
                }
            }
            10 if b.len() >= 20 && matches!(long(b, 12), 0x107..=0x109) => {}
            10 if b.len() >= 20 => {
                return Err(format!(
                    "CAN {node:04X} indication {:04X} · recording stopped",
                    long(b, 12)
                ));
            }
            _ => return Err("Unexpected recording message".into()),
        }
        Ok(())
    }
    pub(super) fn listen_both(&mut self, recorder: Box<Recorder>) -> Result<(), String> {
        self.recorder = Some(recorder);
        let control = self.recorder.as_ref().unwrap().control.clone();
        let stopped = || control.stopped.load(Ordering::Acquire);
        let run = (|| -> Result<&'static str, String> {
            for (standard, extended) in [(Bus::Hs11, Bus::Hs29), (Bus::Ms11, Bus::Ms29)] {
                if stopped() {
                    return Ok("stopped");
                }
                if let Some(node) = self.channel.take() {
                    self.previous_channel = Some((node, std::mem::take(&mut self.filters)));
                }
                self.start_raw(standard, true)?;
                for width in [standard, extended] {
                    if stopped() {
                        return Ok("stopped");
                    }
                    self.add_filter(standard.channel(), &width.filter(None))?;
                }
            }
            self.power()?;
            if stopped() {
                return Ok("stopped");
            }
            let end = self.recorder.as_mut().unwrap().begin(&mut self.journal)?;
            while Instant::now() < end {
                if stopped() {
                    return Ok("stopped");
                }
                if self.count >= MAX_FRAMES {
                    return Err("Two million frame limit reached".into());
                }
                let until = end.min(Instant::now() + Duration::from_millis(100));
                if let Some(frame) = self.next(until)? {
                    self.observe(&frame)?;
                } else {
                    self.recorder.as_mut().unwrap().stamp(false)?;
                }
            }
            Ok("elapsed")
        })();
        let r = self.recorder.as_mut().unwrap();
        let status = run.as_ref().copied().unwrap_or("partial");
        let saved = r.end(status);
        let p = control.progress();
        writeln!(
            self.journal,
            "Recording {status} · {} ms · HS {} · MS {} · {} markers · {} clips",
            p.elapsed_ms, p.hs, p.ms, p.marks, r.clip
        )
        .unwrap();
        if p.hs == 0 || p.ms == 0 {
            writeln!(
                self.journal,
                "One or both networks yielded no frames. Concurrent reception unverified."
            )
            .unwrap()
        }
        if let Err(e) = saved {
            return Err(format!("{} · {e}", run.err().unwrap_or_default()));
        }
        let status = run?;
        if r.writer.mirror_failed {
            writeln!(
                self.journal,
                "Recording review exceeded memory limits. Only disk clips are available."
            )
            .unwrap();
        }
        if let Some((id, bytes)) = r.writer.mirror.take()
            && (p.hs != 0 || p.ms != 0)
        {
            let info = TimelineInfo {
                hs: p.hs,
                ms: p.ms,
                marks: p.marks,
                elapsed_ms: p.elapsed_ms,
                clips: r.clip,
                status: status.to_owned(),
            };
            *control.review.lock().unwrap() = Review::Pending(Arc::new(TimelineReview {
                id,
                bytes: Arc::new(bytes),
                info,
            }));
        }
        Ok(())
    }
}
