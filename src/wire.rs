//! MongoosePro JLR application framing. Evidence and limits in TECHNICAL.md.
//! Only private, fixed read sequences can reach the USB OUT endpoint.
pub(crate) mod cal29;
pub(crate) mod calibration;
pub(crate) mod fault29;
pub(crate) mod freeze;
pub(crate) mod freeze29;
pub(crate) mod inventory;
mod jlr;
pub(crate) mod listen;
pub(crate) mod protocol;
pub(crate) use listen::listen_29;
pub(crate) mod measurement;
pub(crate) mod monitor;
pub(crate) mod obd29;
mod segmented;
pub use measurement::{MAX_MONITOR_KEYS, MonitorOption};
pub use obd29::{emissions_log, telemetry29_log};
mod pin8;
pub(crate) use pin8::ds2_order_valid;
mod power;

// Conservative limits for unattended reads only. This is connector sense,
// never proof of ignition, battery condition or a vehicle-safe voltage.
pub(crate) fn auto_range(mv: u32) -> bool {
    (11500..=15500).contains(&mv)
}
pub(crate) fn auto_power(io: &mut impl Pipe) -> Result<u32, String> {
    let mut device = link(io);
    let (board, tick) = device.identify(&Mode::StartupOnly)?;
    device.ensure_running(&Mode::StartupOnly, board, tick)?;
    let mv = device.sense()?;
    if !device.rx.is_empty() {
        return Err("Unexpected serial data during power check".into());
    }
    Ok(mv)
}
pub use monitor::MonitorControl;
mod address;
mod archive;
pub(crate) mod targeted;
pub(crate) fn valid_module_source(a: &crate::Analysis, source: &str) -> bool {
    targeted::from_analysis(a, source).is_ok()
}
pub use archive::{archive_capture, archive_review};
mod parts;
pub(crate) use parts::IDS as PART_IDS;
pub use parts::{module_capture, module_review};
mod media;
mod snapshot;
mod survey;
pub use media::media_routes;
use survey::Scan;
mod vin;
pub use snapshot::{extended_capture, extended_review, snapshot_capture, snapshot_review};
pub(crate) use vin::match_search;
pub use vin::{vehicle_match, vehicle_search, vin_search_routes};
pub(crate) mod timeline;
pub(crate) use jlr::Bus;
use std::fmt::Write;
use std::time::{Duration, Instant};
pub use survey::{CandidateRoute, SurveyControl, survey_routes};

const DEVICE: u16 = 1;
const CAN: u16 = 0x0501;
const MS: u16 = 0x1501;
const ISO: u16 = 0x0601;
const NORMAL: Duration = Duration::from_secs(2);

pub(crate) trait Pipe {
    fn detached(&self) -> bool {
        false
    }
    fn needs_echo(&self) -> bool {
        true
    }
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}
pub(crate) enum Mode {
    Identify,
    StartupOnly,
    VinSearch(std::sync::Arc<SurveyControl>),
    CheckPin8,
    Timeline(Box<timeline::Recorder>),
    Parking(crate::gateway::Reference, std::sync::Arc<SurveyControl>),
    Body(
        crate::capture::body_ds2::Reference,
        std::sync::Arc<SurveyControl>,
    ),
    Heater(
        crate::capture::heater_ds2::Reference,
        std::sync::Arc<SurveyControl>,
    ),
    Listen(Bus),
    Discover(Bus),
    Archive(targeted::Request, std::sync::Arc<SurveyControl>),
    Parts(targeted::Request, std::sync::Arc<SurveyControl>),
    Fault(
        snapshot::Request,
        std::sync::Arc<SurveyControl>,
        snapshot::Kind,
    ),
    Media(u16, String, std::sync::Arc<SurveyControl>),
    Inspection(u16, String, std::sync::Arc<SurveyControl>),
    Address(u16, String, std::sync::Arc<SurveyControl>),
    Survey(u16, String, std::sync::Arc<SurveyControl>),
    Obd,
    Cal29(std::sync::Arc<SurveyControl>),
    Vin29(std::sync::Arc<SurveyControl>),
    Fault29(std::sync::Arc<SurveyControl>),
    Readiness29(std::sync::Arc<SurveyControl>),
    Obd29(std::sync::Arc<SurveyControl>),
    Freeze29(std::sync::Arc<SurveyControl>),
    Scan,
    Freeze(std::sync::Arc<SurveyControl>),
    Calibration(std::sync::Arc<SurveyControl>),
    Monitor(std::sync::Arc<MonitorControl>),
    Telemetry29(std::sync::Arc<MonitorControl>),
    Measurement(
        std::sync::Arc<crate::Sdd>,
        u16,
        String,
        Vec<u32>,
        std::sync::Arc<MonitorControl>,
    ),
}

impl Mode {
    fn check_startup(&self) -> Result<(), String> {
        match self {
            Self::Identify
            | Self::StartupOnly
            | Self::CheckPin8
            | Self::Listen(_)
            | Self::Discover(_)
            | Self::Obd
            | Self::Scan => Ok(()),
            Self::Timeline(recorder) => recorder.check_startup(),
            Self::Measurement(_, _, _, _, c) | Self::Monitor(c) | Self::Telemetry29(c) => c.check(),
            Self::VinSearch(c)
            | Self::Parking(_, c)
            | Self::Body(_, c)
            | Self::Heater(_, c)
            | Self::Archive(_, c)
            | Self::Parts(_, c)
            | Self::Fault(_, c, _)
            | Self::Media(_, _, c)
            | Self::Inspection(_, _, c)
            | Self::Address(_, _, c)
            | Self::Survey(_, _, c)
            | Self::Vin29(c)
            | Self::Cal29(c)
            | Self::Fault29(c)
            | Self::Readiness29(c)
            | Self::Obd29(c)
            | Self::Freeze29(c)
            | Self::Freeze(c)
            | Self::Calibration(c) => c.check(),
        }
    }

    pub(crate) fn ds2_control(&self) -> Option<&std::sync::Arc<SurveyControl>> {
        match self {
            Self::Parking(_, c) | Self::Heater(_, c) | Self::Body(_, c) => Some(c),
            _ => None,
        }
    }
}

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn long(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn request(node: u16, op: u16, seq: u16, payload: &[u8]) -> Vec<u8> {
    let n = 12 + payload.len() as u16;
    let mut out = Vec::new();
    for v in [n, n ^ 0x51e6, node, 0, op, seq, u16::from(op == 8), 0] {
        out.extend(v.to_le_bytes())
    }
    out.extend(payload);
    out
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Transmission {
    Idle,
    Waiting,
    Confirmed,
}

struct Link<'a, T: Pipe> {
    pipe: &'a mut T,
    seq: u16,
    rx: Vec<u8>,
    log: String,
    count: usize,
    listen_ids: Option<std::collections::HashSet<u32>>,
    rejected_can: usize,
    probe: Option<protocol::Window>,
    channel: Option<u16>,
    opened: bool,
    filters: Vec<u32>,
    supply: power::Supply,
    automatic: bool,
    tx: Transmission,
    single_frame: Option<freeze::Window>,
    calibration: Option<calibration::Guard>,
    segmented: Option<segmented::Guard>,
    obd29: Option<obd29::Guard>,
    freeze29: Option<freeze29::Guard>,
    journal: String,
    extended: bool,
    discovering: bool,
    inbox: jlr::Inbox,
    line: pin8::Line,
    ds2: Option<std::sync::Arc<SurveyControl>>,
    recorder: Option<Box<timeline::Recorder>>,
    previous_channel: Option<(u16, Vec<u32>)>,
}

impl<T: Pipe> Link<'_, T> {
    fn next(&mut self, end: Instant) -> Result<Option<Vec<u8>>, String> {
        while Instant::now() < end {
            if self.rx.len() >= 4 {
                let n = word(&self.rx, 0);
                if !(12..=6144).contains(&n) || n ^ 0x51e6 != word(&self.rx, 2) {
                    return Err("Bad USB envelope".into());
                }
                let size = n as usize + 4;
                if self.rx.len() >= size {
                    let b = self.rx[4..size].to_vec();
                    self.rx.drain(..size);
                    return Ok(Some(b));
                }
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match self.pipe.receive(left)? {
                Some(chunk) => self.rx.extend(chunk),
                None => break,
            }
        }
        Ok(None)
    }
    fn ingest(&mut self, b: &[u8]) -> Result<(), String> {
        // The driver has only one outstanding command. A second response,
        // even one with a plausible future sequence, is never bus traffic.
        if word(b, 4) & 0x8000 != 0 {
            return Err("Unexpected adapter reply outside the matching command".into());
        }
        if self.probe.is_some() {
            return self.probe_ingest(b);
        }
        if self.listen_ids.is_some()
            && (word(b, 0) != 0 || Some(word(b, 2)) != self.channel || word(b, 4) != 9)
        {
            return Err("Unexpected indication during CAN recording".into());
        }
        if let Some(guard) = self.segmented.as_mut() {
            guard.check(b, self.seq, self.tx == Transmission::Confirmed)?;
        }
        if let Some(guard) = self.freeze29.as_mut() {
            guard.check(b, self.seq, self.tx == Transmission::Confirmed)?;
        }
        if let Some(guard) = self.obd29.as_mut() {
            guard.check(b, self.seq, self.tx == Transmission::Confirmed)?;
        }
        if let Some(guard) = self.calibration.as_mut() {
            guard.check(b, self.seq, self.tx == Transmission::Confirmed)?;
        }
        if self.recorder.is_some() && matches!(word(b, 4), 9 | 10) {
            return self.observe(b);
        }
        if word(b, 0) != 0 || Some(word(b, 2)) != self.channel {
            return Ok(());
        }
        if let Some(window) = self.single_frame.as_mut() {
            window.check(b, self.seq, self.tx == Transmission::Confirmed)?;
        }
        match word(b, 4) {
            10 if b.len() >= 20
                && matches!(long(b, 12), 0x101..=0x105 | 0x10b..=0x10d | 0x110..=0x115 | 0x118..=0x119 | 0x123 | 0x20a) =>
            {
                return Err(format!(
                    "Adapter indicated failure {:04X} · sequence {}",
                    long(b, 12),
                    word(b, 6)
                ));
            }
            10 if b.len() >= 20 && long(b, 12) == 0x106 => {
                if self.tx != Transmission::Waiting || word(b, 6) != self.seq {
                    return Err("Transmission unconfirmed · stale or duplicate completion".into());
                }
                self.tx = Transmission::Confirmed;
            }
            10 if self.channel == Some(pin8::LINE) && (b.len() < 20 || long(b, 12) != 0x108) => {
                return Err("Unexpected serial status or stale confirmation".into());
            }
            9 if self.channel == Some(pin8::LINE) => self.receive_line(b)?,
            9 => {
                if b.len() < 28 || b.len() != 24 + word(b, 22) as usize || b.len() > 36 {
                    return Err("Invalid CAN packet size".into());
                }
                let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
                let flags = long(b, 12);
                if (flags & 0x100 != 0) != self.extended
                    || id > if self.extended { 0x1fffffff } else { 0x7ff }
                    || b.len() == 28
                    || flags & 0xc0000001 != 0
                {
                    if self.discovering && self.inbox.rx == Some(id) {
                        return Err(format!(
                            "Invalid frame on expected reply ID {id:X} · flags {flags:08X} · {} bytes",
                            b.len() - 28
                        ));
                    }
                    if self.listen_ids.is_some() && !self.filters.is_empty() {
                        self.rejected_can += 1;
                    }
                    return Ok(());
                }
                if self.channel == Some(ISO)
                    && !(id == 0x7e8 || (id == 0x7e9 && self.filters.len() == 2))
                {
                    return Ok(());
                }
                if self.discovering && self.inbox.rx != Some(id) {
                    return Ok(());
                }
                if (self.discovering || self.channel == Some(ISO))
                    && self.tx != Transmission::Confirmed
                {
                    return Err("CAN response outside a confirmed transmission".into());
                }
                if self.inbox.rx.is_some() {
                    if self.inbox.frames.len() >= 600 {
                        return Err("Too many frames for one response".into());
                    }
                    self.inbox.timestamp = long(b, 16);
                    self.inbox.frames.push_back(b[28..].to_vec());
                }
                // Only count during the acknowledged filter window. Drain
                // traffic during setup and removal without retaining it.
                if self.listen_ids.is_some() && self.filters.is_empty() {
                    return Ok(());
                }
                if self.count >= 50000 {
                    return Err("Capture limit reached".into());
                }
                if let Some(ids) = &mut self.listen_ids {
                    ids.insert(id);
                }
                let us = long(b, 16);
                let name = if self.channel == Some(MS) {
                    "ms0"
                } else {
                    "hs0"
                };
                let width = if self.extended { 8 } else { 3 };
                write!(
                    self.log,
                    "({}.{:06}) {name} {id:0width$X}#",
                    us / 1000000,
                    us % 1000000
                )
                .unwrap();
                for x in &b[28..] {
                    write!(self.log, "{x:02X}").unwrap()
                }
                self.log.push('\n');
                self.count += 1;
            }
            _ => {}
        }
        Ok(())
    }
    fn command(&mut self, node: u16, op: u16, data: &[u8]) -> Result<Vec<u8>, String> {
        self.command_until(node, op, data, None)
    }
    fn command_until(
        &mut self,
        node: u16,
        op: u16,
        data: &[u8],
        limit: Option<Instant>,
    ) -> Result<Vec<u8>, String> {
        let startup = node == DEVICE && matches!(op, 0x100 | 0x103 | 0x109 | 3);
        if startup && !self.rx.is_empty() {
            return Err("Unexpected data before adapter startup command".into());
        }
        if limit.is_some_and(|end| Instant::now() >= end) {
            return Err("Firmware startup timed out".into());
        }
        // The reference driver widens a nonzero byte to a 16-bit field.
        // Compare the entire returned word. A short sequence is not an
        // identity check, and a response already buffered cannot be ours.
        if op == 8 && !self.rx.is_empty() {
            return Err("Trailing adapter data before transmission".into());
        }
        self.tx = if op == 8 {
            Transmission::Waiting
        } else {
            Transmission::Idle
        };
        let mut buffered = self.rx.len();
        self.seq = self.seq % 255 + 1;
        let seq = self.seq;
        if let Some(control) = &self.ds2 {
            control.check()?;
        }
        // Only attempt cleanup for an open we actually tried to send.
        // An error during send still leaves device state uncertain.
        match (node, op) {
            (DEVICE, 3) => self.opened = true,
            (pin8::LINE, 6) => self.channel = Some(node),
            _ => {}
        }
        if self.probe.is_some() && op == 8 {
            self.check_probe_request(node, data)?;
        }
        self.pipe.send(&request(node, op, seq, data))?;
        if self.probe.is_some() && op == 8 {
            writeln!(
                self.log,
                "# sent seq={seq} id={:X} data=0201000000000000",
                u32::from_be_bytes(data[12..16].try_into().unwrap())
            )
            .unwrap();
        }
        let deadline = Instant::now() + NORMAL;
        let deadline = limit.map_or(deadline, |end| end.min(deadline));
        while let Some(b) = self.next(deadline)? {
            if word(&b, 0) == 0
                && word(&b, 2) == node
                && word(&b, 4) == (op | 0x8000)
                && word(&b, 6) == seq
            {
                if buffered > 0 {
                    return Err("Adapter reply began before its request".into());
                }
                if startup && !self.rx.is_empty() {
                    return Err("Trailing data in adapter startup reply".into());
                }
                if self.pipe.detached() && !self.rx.is_empty() {
                    return Err("Unexpected data after disconnected adapter reply".into());
                }
                if op == 0x100 {
                    return if b.len() == 12 {
                        Ok(b)
                    } else {
                        Err("Unexpected echo length".into())
                    };
                }
                if b.len() < 20 {
                    return Err("Short adapter response".into());
                }
                let status = long(&b, 12);
                if self.probe.is_some() && op == 8 {
                    writeln!(self.log, "# ack seq={seq} status={status:04X}").unwrap();
                }
                if !matches!((op, status), (_, 0) | (8, 0x100))
                    && !(op == 0x103 && status == 7 && &b[20..] == b"Board already in firmware\0")
                {
                    return Err(format!(
                        "Adapter command {op:04X} failed, status {status:08X}"
                    ));
                }
                if op == 0x103 && status == 0 && (b.len() != 21 || b[20] != 0) {
                    return Err("Unexpected firmware start acknowledgement".into());
                }
                return Ok(b);
            }
            buffered = buffered.saturating_sub(b.len() + 4);
            if startup {
                return Err("Unexpected adapter startup response".into());
            }
            if self.pipe.detached() {
                return Err("Unexpected data during disconnected adapter check".into());
            }
            self.ingest(&b)?;
        }
        Err(format!("No matching reply to adapter command {op:04X}"))
    }
    fn collect(&mut self, ms: u64) -> Result<(), String> {
        let end = Instant::now() + Duration::from_millis(ms);
        while let Some(frame) = self.next(end)? {
            self.ingest(&frame)?
        }
        Ok(())
    }
    fn board_info(&mut self, limit: Option<Instant>) -> Result<(BoardIdentity, u32), String> {
        let b = self.command_until(DEVICE, 0x109, &[], limit)?;
        let board = BoardIdentity::parse(&b).ok_or("Unrecognized board information length")?;
        Ok((board, long(&b, 16)))
    }
    fn identify(&mut self, mode: &Mode) -> Result<(BoardIdentity, u32), String> {
        mode.check_startup()?;
        if self.pipe.needs_echo() {
            self.command(DEVICE, 0x100, &[])?;
            mode.check_startup()?;
        }
        self.board_info(None)
    }
    // A successful jump only acknowledges the request. While it starts, send
    // board queries only. Never replay a jump or retry an unanswered query.
    fn wait_running(
        &mut self,
        mode: &Mode,
        expected: BoardIdentity,
        end: Instant,
    ) -> Result<(), String> {
        loop {
            mode.check_startup()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("Firmware startup timed out".into());
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
            mode.check_startup()?;
            let (board, tick) = self.board_info(Some(end))?;
            if Instant::now() >= end {
                return Err("Firmware startup timed out".into());
            }
            let starting = BoardIdentity {
                state: 2,
                ..expected
            };
            match (board, tick) {
                (b, 0) if b == starting || b == expected => continue,
                (b, _) if b == expected => return Ok(()),
                _ => return Err("Board changed during firmware startup".into()),
            }
        }
    }
    fn ensure_running(
        &mut self,
        mode: &Mode,
        board: BoardIdentity,
        tick: u32,
    ) -> Result<BoardIdentity, String> {
        if !board.reference_match() {
            return Err("Adapter identity mismatch".into());
        }
        let running = BoardIdentity { state: 1, ..board };
        if board.state == 2 {
            if tick != 0 {
                return Err("Conflicting bootloader state and firmware tick".into());
            }
            self.command(DEVICE, 0x103, &[])?;
            self.wait_running(mode, running, Instant::now() + Duration::from_secs(5))?;
            mode.check_startup()?;
        } else if matches!(mode, Mode::StartupOnly) && tick == 0 {
            self.wait_running(mode, running, Instant::now() + Duration::from_secs(5))?;
        }
        Ok(running)
    }
    fn run(&mut self, mode: Mode) -> Result<String, String> {
        let (board, tick) = self.identify(&mode)?;
        mode.check_startup()?;
        let info = board.summary();
        if matches!(mode, Mode::Identify) {
            return Ok(format!("{info}. No CAN channel opened."));
        }
        if !board.reference_match() {
            return Err(format!(
                "{info}. No matching capture reference. CAN and serial blocked."
            ));
        }
        if matches!(mode, Mode::CheckPin8) {
            if board.state != 1 {
                return Err(format!("{info}. Pin 8 setup requires running firmware."));
            }
            self.select_pin8()?;
            return Ok(format!("{info}. No diagnostic payload sent."));
        }
        let started = Instant::now();
        let running = self.ensure_running(&mode, board, tick)?;
        if matches!(mode, Mode::StartupOnly) {
            let source = if board.state == 2 {
                "Started"
            } else {
                "Already running"
            };
            return Ok(format!(
                "{source} · {} · nonzero tick verified in {} ms. No channel opened.",
                running.summary(),
                started.elapsed().as_millis()
            ));
        }
        self.command(DEVICE, 3, &[])?;
        mode.check_startup()?;
        // Device open can reset the tick. Compare identity and state only.
        if self.board_info(None)?.0 != running {
            return Err("Board identity or firmware state mismatch".into());
        }
        mode.check_startup()?;
        self.power()?;
        mode.check_startup()?;
        match mode {
            Mode::Measurement(db, year, engine, keys, control) => {
                self.measure(&db, year, &engine, &keys, &control)?
            }
            Mode::Timeline(r) => self.listen_both(r)?,
            Mode::Listen(bus) => self.open_raw(bus, true)?,
            Mode::Discover(bus) => self.open_raw(bus, false)?,
            Mode::Archive(request, control) => self.read_archive(request, &control)?,
            Mode::Parts(request, control) => self.read_parts(request, &control)?,
            Mode::Fault(request, control, kind) => self.read_fault(request, &control, kind)?,
            Mode::VinSearch(control) => self.find_vehicle(&control)?,
            Mode::Address(year, engine, control) => {
                self.address_scan(year, &engine, &control, None)?
            }
            Mode::Survey(year, engine, control) => {
                self.survey(year, &engine, &control, Scan::Quick)?
            }
            Mode::Media(year, engine, control) => {
                self.survey(year, &engine, &control, Scan::Media)?
            }
            Mode::Inspection(year, engine, control) => {
                self.survey(year, &engine, &control, Scan::Inspection)?
            }
            Mode::Identify | Mode::StartupOnly | Mode::CheckPin8 => unreachable!(),
            Mode::Parking(reference, _) => self.parking(reference)?,
            Mode::Body(reference, _) => self.body(reference)?,
            Mode::Heater(reference, _) => self.heater(reference)?,
            Mode::Vin29(control) => self.read_vin29(&control)?,
            Mode::Cal29(control) => self.read_cal29(&control)?,
            Mode::Fault29(control) => self.read_fault29(&control)?,
            Mode::Readiness29(control) => self.read_obd29(obd29::Job::Readiness(&control))?,
            Mode::Obd29(control) => self.read_obd29(obd29::Job::Snapshot(&control))?,
            Mode::Telemetry29(control) => self.read_obd29(obd29::Job::stream(&control))?,
            Mode::Freeze29(control) => self.read_freeze29(&control)?,
            Mode::Obd | Mode::Scan | Mode::Freeze(_) | Mode::Calibration(_) | Mode::Monitor(_) => {
                if matches!(mode, Mode::Freeze(_) | Mode::Monitor(_)) {
                    self.single_frame = Some(freeze::Window::Idle);
                }
                if matches!(mode, Mode::Calibration(_)) {
                    self.calibration = Some(Default::default());
                }
                self.channel = Some(ISO);
                self.command(ISO, 6, &[0, 0, 0, 0, 0x20, 0xa1, 7, 0])?;
                self.command(ISO, 0x12, &[1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0])?;
                self.add_filter(
                    ISO,
                    &[
                        2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 7, 0xe8, 0, 0, 0, 7, 0xe0, 0,
                    ],
                )?;
                if matches!(
                    mode,
                    Mode::Scan | Mode::Freeze(_) | Mode::Calibration(_) | Mode::Monitor(_)
                ) {
                    self.add_filter(
                        ISO,
                        &[
                            2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 7, 0xe9, 0, 0, 0, 7, 0xe1, 0,
                        ],
                    )?;
                    if let Mode::Monitor(control) = mode {
                        self.record_obd(&control)?;
                    } else if let Mode::Calibration(control) = mode {
                        self.read_calibration(&control)?;
                    } else if let Mode::Freeze(control) = mode {
                        self.read_freeze(&control)?;
                    } else {
                        for service in
                            [&[9, 10][..], &[3], &[7], &[10], &[1, 5], &[1, 12], &[1, 13]]
                        {
                            self.obd_read(service)?;
                        }
                    }
                } else {
                    self.obd_read(&[1, 0])?;
                    self.obd_read(&[9, 2])?;
                }
            }
        }
        self.power()?;
        Ok(info)
    }
    fn add_filter(&mut self, node: u16, payload: &[u8]) -> Result<(), String> {
        let reply = self.command(node, 13, payload)?;
        if reply.len() != 24 {
            return Err("Missing filter handle".into());
        }
        let handle = long(&reply, 20);
        if self.filters.contains(&handle) {
            return Err("Duplicate filter handle".into());
        }
        self.filters.push(handle);
        Ok(())
    }
    fn obd_send(&mut self, service: &[u8]) -> Result<(), String> {
        let mut data = vec![
            64,
            0,
            0,
            0,
            232,
            3,
            0,
            0,
            (4 + service.len()) as u8,
            0,
            0,
            0,
            0,
            0,
            7,
            0xdf,
        ];
        data.extend(service);
        write!(self.journal, "\n7DF {service:02X?}").unwrap();
        if let Some(window) = self.single_frame.as_mut() {
            *window = freeze::Window::Receiving(0);
        }
        self.command(ISO, 8, &data)?;
        Ok(())
    }
    fn obd_read(&mut self, service: &[u8]) -> Result<(), String> {
        let begin = self.log.len();
        self.obd_send(service)?;
        self.collect(1300)?;
        if let Some(window) = self.single_frame.as_mut() {
            *window = freeze::Window::Idle;
        }
        if !self.rx.is_empty() {
            return Err("Partial adapter packet at the end of the OBD window".into());
        }
        if self.tx != Transmission::Confirmed {
            return Err("Transmit completion unconfirmed. Further requests stopped.".into());
        }
        let a = crate::analyze(self.log[begin..].to_string());
        for id in ["7E8", "7E9"].iter().take(self.filters.len()) {
            let count = a
                .packets
                .iter()
                .filter(|p| {
                    p.source.ends_with(id)
                        && p.bytes.first() == Some(&(service[0] + 64))
                        && p.bytes[1..].starts_with(&service[1..])
                        && p.description.is_some()
                })
                .count();
            write!(
                self.journal,
                " · {id} {}",
                if count == 0 {
                    "no decoded reply"
                } else {
                    "answered"
                }
            )
            .unwrap();
        }
        self.power()
    }
    fn close(&mut self) -> Vec<String> {
        let mut errors = vec![];
        while let Some(node) = self.channel {
            while !self.filters.is_empty() {
                if let Err(e) = self.remove_filter(node) {
                    errors.push(e)
                }
            }
            if let Err(e) = self.command(node, 7, &[]) {
                errors.push(e)
            }
            self.channel = None;
            if let Some((other, filters)) = self.previous_channel.take() {
                self.channel = Some(other);
                self.filters = filters;
            }
        }
        if self.opened {
            if let Err(e) = self.command(DEVICE, 5, &[]) {
                errors.push(e)
            }
        }
        if !self.rx.is_empty() {
            errors.push("Trailing data after adapter close".into());
        }
        errors
    }
}

// The original USBPcap B2 version query independently returns the same
// two words as the board reply. Never retain the adjacent serial number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BoardIdentity {
    pub kind: u8,
    pub state: u8,
    pub firmware: u32,
    pub bootloader: u32,
}
pub(crate) fn version(word: u32) -> String {
    let [a, b, c, d] = word.to_be_bytes();
    format!("{a}.{b}.{c}.{d}")
}
impl BoardIdentity {
    pub fn parse(b: &[u8]) -> Option<Self> {
        (b.len() == 180).then(|| Self {
            kind: b[20],
            state: b[21],
            firmware: long(b, 36),
            bootloader: long(b, 32),
        })
    }
    fn reference_firmware(self) -> bool {
        self.kind == 5 && self.firmware == 0x01011000 && matches!(self.state, 1 | 2)
    }
    pub fn reference_match(self) -> bool {
        self.reference_firmware() && self.bootloader == 0x01010800
    }
    pub fn summary(self) -> String {
        format!(
            "Board {} · status {} · firmware {} · bootloader {}",
            self.kind,
            self.state,
            version(self.firmware),
            version(self.bootloader)
        )
    }
}

// Keep the detached check independent of the vehicle session's read paths.
// Even if an active operation were accidentally added, reject its outbound
// packet before it reaches USB. This restricts host commands, not electrical behavior.
struct Detached<'a, T>(&'a mut T);
impl<T: Pipe> Pipe for Detached<'_, T> {
    fn detached(&self) -> bool {
        true
    }
    fn needs_echo(&self) -> bool {
        self.0.needs_echo()
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.0.receive(timeout)
    }
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        if b.len() < 16 {
            return Err("Missing adapter header".into());
        }
        let data = &b[16..];
        let allowed = match (word(b, 4), word(b, 8)) {
            (DEVICE, 0x100 | 0x103 | 0x109) | (CAN | MS | pin8::LINE, 7) => data.is_empty(),
            (pin8::LINE, 6) => data == [0, 0, 0, 0, 0x80, 0x25, 0, 0],
            (pin8::LINE, 0x12) => data == [1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0],
            (pin8::LINE, 0x10) => data == [1, 0, 0, 0, 0x16, 0, 0, 0, 2, 0, 0, 0],
            (CAN, 6) => data == [0, 0, 0, 0x10, 0x20, 0xa1, 7, 0],
            (MS, 6) => data == [0, 0, 0, 0x10, 0x48, 0xe8, 1, 0],
            (CAN, 0x12) => data == [1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0],
            (MS, 0x12) => data == [1, 0, 0, 0, 3, 0, 0, 0, 11, 0, 0, 0],
            (CAN | MS, 13) => matches!(data, [0, 0, 0, 0, 0, 0 | 1, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0]),
            (CAN | MS, 14) => data.len() == 8 && data[..4] == [0; 4],
            _ => false,
        };
        if !allowed || b != request(word(b, 4), word(b, 8), word(b, 10), data) {
            return Err("Command outside disconnected check".into());
        }
        self.0.send(b)
    }
}

pub(crate) fn adapter_check(
    io: &mut impl Pipe,
    stable: impl Fn() -> bool,
) -> Result<BoardIdentity, AdapterFailure> {
    let mut pipe = Detached(io);
    let mut link = link(&mut pipe);
    let (board, tick) = link
        .identify(&Mode::StartupOnly)
        .map_err(|_| AdapterFailure::Identity)?;
    if !stable() {
        return Err(AdapterFailure::Changed);
    }
    let running = link
        .ensure_running(&Mode::StartupOnly, board, tick)
        .map_err(|_| AdapterFailure::Startup)?;
    for stage in [AdapterFailure::Pin8, AdapterFailure::Hs, AdapterFailure::Ms] {
        if !stable() {
            return Err(AdapterFailure::Changed);
        }
        let result = match stage {
            AdapterFailure::Pin8 => link.select_pin8(),
            _ => {
                let (standard, extended) = if stage == AdapterFailure::Hs {
                    (Bus::Hs11, Bus::Hs29)
                } else {
                    (Bus::Ms11, Bus::Ms29)
                };
                let node = standard.channel();
                link.start_raw(standard, true)
                    .and_then(|_| link.add_filter(node, &standard.filter(None)))
                    .and_then(|_| link.add_filter(node, &extended.filter(None)))
            }
        };
        if !link.close().is_empty() {
            return Err(AdapterFailure::Cleanup);
        }
        if result.is_err() || link.count != 0 || !link.log.is_empty() {
            return Err(stage);
        }
    }
    Ok(running)
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AdapterFailure {
    Identity,
    Startup,
    Changed,
    Pin8,
    Hs,
    Ms,
    Cleanup,
}

// The disconnected check accepts a single matching reply for each request.
// In particular, a board reply buffered alongside the echo is stale.
pub(crate) fn board_only(io: &mut impl Pipe) -> Result<BoardIdentity, String> {
    let mut link = link(io);
    link.identify(&Mode::Identify).map(|(board, _)| board)
}

fn link<T: Pipe>(io: &mut T) -> Link<'_, T> {
    Link {
        pipe: io,
        seq: 0,
        rx: vec![],
        log: String::new(),
        count: 0,
        listen_ids: None,
        rejected_can: 0,
        probe: None,
        channel: None,
        opened: false,
        filters: vec![],
        supply: Default::default(),
        automatic: false,
        tx: Transmission::Idle,
        single_frame: None,
        calibration: None,
        segmented: None,
        obd29: None,
        freeze29: None,
        journal: String::new(),
        extended: false,
        discovering: false,
        inbox: jlr::Inbox::default(),
        line: pin8::Line::default(),
        ds2: None,
        recorder: None,
        previous_channel: None,
    }
}

pub(crate) fn exchange(io: &mut impl Pipe, mode: Mode) -> (String, String) {
    let mut link = link(io);
    let identity_only = matches!(mode, Mode::Identify | Mode::StartupOnly | Mode::CheckPin8);
    let label = match &mode {
        Mode::Parking(r, _) => Some(("PAM".to_string(), r.vin.clone())),
        Mode::Heater(r, _) => Some(("AHCM".to_string(), r.vin.clone())),
        Mode::Body(r, _) => Some((r.module.clone(), r.vin.clone())),
        _ => None,
    };
    link.ds2 = mode.ds2_control().cloned();
    let stream = match &mode {
        Mode::Telemetry29(c) | Mode::Monitor(c) => Some(c.clone()),
        _ => None,
    };
    let emissions = match &mode {
        Mode::Vin29(c)
        | Mode::Cal29(c)
        | Mode::Fault29(c)
        | Mode::Readiness29(c)
        | Mode::Obd29(c)
        | Mode::Freeze29(c) => Some(c.clone()),
        _ => None,
    };
    let mut result = stream
        .as_deref()
        .map_or(Ok(()), MonitorControl::check)
        .and_then(|_| emissions.as_deref().map_or(Ok(()), SurveyControl::check))
        .and_then(|_| link.run(mode));
    // Finish the in-flight response. Stop must never block channel or device
    // release, but a stop during either close still invalidates the recording.
    let ds2 = link.ds2.take();
    let failures = link.close();
    if let Some(control) = stream {
        result = result.and_then(|info| control.check().map(|_| info));
    }
    if let Some(control) = ds2.or(emissions) {
        result = result.and_then(|info| control.check().map(|_| info));
    }
    if let Some(recorder) = &link.recorder {
        recorder.finish_channels(result.is_ok() && failures.is_empty());
    }
    if let Some((module, vin)) = &label
        && !link.log.is_empty()
    {
        let origin = if result.is_ok() && failures.is_empty() {
            "recording"
        } else {
            "incomplete"
        };
        let header = serde_json::json!({"event":"session","version":1,"protocol":"DS2","pin":8,"module":module,"vin":vin,"origin":origin});
        link.log.insert_str(0, &format!("{header}\n"));
    }
    let mut note = result.unwrap_or_else(|e| format!("Incomplete session · {e}"));
    if label.is_some() {
        write!(note, " · {} received serial chunks", link.count).unwrap();
    } else if !identity_only {
        write!(note, " · {} received frames", link.count).unwrap();
    }
    if !failures.is_empty() {
        note.push_str(&format!(" Cleanup incomplete · {}", failures.join(", ")))
    }
    link.supply.report(&mut note);
    note.push_str(&link.journal);
    (note, link.log)
}

#[cfg(test)]
mod tests {
    mod address_tests;
    mod body_tests;
    mod cal29_tests;
    mod calibration_tests;
    mod fault29_tests;
    mod filter_trace;
    mod freeze29_tests;
    mod freeze_tests;
    mod heater_tests;
    mod inspection_tests;
    mod listen_tests;
    mod measurement_tests;
    mod media_tests;
    mod obd29_tests;
    mod parts_tests;
    mod pin8_tests;
    mod power_tests;
    mod protocol_tests;
    mod snapshot_tests;
    mod startup_reply_tests;
    mod startup_stop_tests;
    mod startup_tests;
    mod telemetry_tests;
    mod timeline_tests;
    mod transaction_tests;
    mod vin_tests;
    use super::*;
    use std::collections::VecDeque;
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    fn set_board_state(r: &mut [u8], state: u8) {
        assert_eq!(r.len(), 184);
        r[25] = state;
        let tick: u32 = if state == 1 { 300 } else { 0 };
        r[20..24].copy_from_slice(&tick.to_le_bytes());
    }
    // E1 and E2 USBPcap records. Redacted upstream VIN. No physical target implied.
    const FIRST: &str =
        "2400c2510000010609000000000000000000000068405c000c000c00000007e8064100983ba01300";
    const VIN: &str = concat!(
        "2400c251000001060900000000000000000000006c1e5c000c000c00000007e81014490201524544",
        "2800ce51000001060a000000000000000e010000fc1f5c0040000000000007e030000000000000000c000000",
        "2400c251000001060900000000000000000000001c235c000c000c00000007e82141435445445649",
        "2400c25100000106090000000000000000000000b42b5c000c000c00000007e8224e303030303030"
    );
    #[derive(Default)]
    struct Fake {
        queue: VecDeque<Vec<u8>>,
        ops: Vec<u16>,
        fw_bad: bool,
        power_lost: bool,
        fail_at: u16,
        stale: bool,
        missing_done: bool,
        reads: Vec<Vec<u8>>,
        requests: Vec<Vec<u8>>,
        fault: &'static str,
        stage: u8,
        id: u32,
        vin: Vec<u8>,
        stop_after_vin: Option<std::sync::Arc<SurveyControl>>,
        stop_monitor: Option<std::sync::Arc<MonitorControl>>,
    }
    impl Pipe for Fake {
        fn send(&mut self, b: &[u8]) -> Result<(), String> {
            let op = word(b, 8);
            self.ops.push(op);
            self.requests.push(b.to_vec());
            if self.fail_at == op || (op == 7 && self.fault == "hs close") {
                return Err("offline".into());
            }
            let mut r = match op {
                0x100 => hex("0c00ea51000001000081010000000000"),
                0x109 => {
                    let mut r = hex(
                        "b4005251000001000981030000000000000000002c01000005010101b4b00000d85500000008010100100101",
                    );
                    r.resize(184, 0);
                    if self.fault == "boot mismatch"
                        || (self.fault == "boot changed" && self.ops.contains(&3))
                    {
                        r[36] ^= 1;
                    }
                    if self.fault == "bootloader state" {
                        set_board_state(&mut r, 2);
                    }
                    if self.fw_bad {
                        r[40] = 1
                    }
                    r
                }
                0x0c => {
                    let mut r =
                        hex("1c00fa51000001000c8006000000000000000000e80300000300000000000000");
                    if !self.power_lost && !(self.fault == "power loss" && self.reads.len() >= 2) {
                        r[28..32].copy_from_slice(&12000u32.to_le_bytes())
                    }
                    r
                }
                13 => hex("1800fe51000001060d800a0000000000000000004c713d000c492000"),
                8 => hex("1800fe510000010608800b000100000000010000f0085c0000000000"),
                _ => hex("1500f351000001000380020000000000000000000000000000"),
            };
            r[6..8].copy_from_slice(&b[4..6]);
            r[8..10].copy_from_slice(&(op | 0x8000).to_le_bytes());
            r[10..12].copy_from_slice(&b[10..12]);
            if self.stale {
                r[10] = 0
            }
            if op == 13 && word(b, 4) == ISO {
                let second = self.ops.iter().filter(|op| **op == 13).count() == 2;
                if second {
                    r[24] += 1;
                }
                assert_eq!(
                    &b[16..],
                    hex(if second {
                        "020000004000000000000007e900000007e100"
                    } else {
                        "020000004000000000000007e800000007e000"
                    })
                );
            }
            if op == 13 && word(b, 4) != ISO {
                self.id = u32::from_be_bytes(b[28..32].try_into().unwrap());
                if self.id == 0 {
                    let is_ext = b[21] == 1;
                    r.extend(Self::incoming(
                        word(b, 4),
                        if is_ext { 0x18daf110 } else { 0x720 },
                        &[0xab; 8],
                    ));
                }
            }
            if op == 8 && word(b, 4) != ISO {
                self.vehicle(b, &mut r);
            } else if op == 8 {
                assert_eq!(word(b, 4), ISO);
                assert_eq!(&b[16..24], hex("40000000e8030000"));
                assert_eq!(long(b, 24) as usize, b.len() - 28);
                assert_eq!(&b[28..32], hex("000007df"));
                self.reads.push(b[32..].to_vec());
                let mut done = hex("1400f251000001060a000b0001000000060100001c0a5c00");
                done[10..12].copy_from_slice(&b[10..12]);
                if self.missing_done {
                    done[10] = 0;
                }
                r.extend(done);
                match &b[32..] {
                    [1, 0] if self.fault.starts_with("monitor") => {
                        let mut frame = hex(FIRST);
                        frame[35..39].copy_from_slice(
                            &if self.fault == "monitor empty" {
                                0u32
                            } else {
                                0x08100000u32
                            }
                            .to_be_bytes(),
                        );
                        r.extend(frame);
                    }
                    [1, pid @ (12 | 5)] if self.fault.starts_with("monitor") => {
                        let mut frame = hex(FIRST);
                        if self.fault == "monitor wrong" {
                            frame[31] = 0xe9;
                        }
                        frame[32..].copy_from_slice(if *pid == 12 {
                            &[4, 0x41, 12, 12, 128, 0, 0, 0]
                        } else {
                            &[3, 0x41, 5, 120, 0, 0, 0, 0]
                        });
                        if self.fault == "monitor mismatch" {
                            frame[34] = 5;
                        }
                        r.extend(frame.clone());
                        if self.fault == "monitor duplicate" {
                            r.extend(frame);
                        }
                        if let Some(control) = &self.stop_monitor {
                            control.stop();
                        }
                    }
                    [1, 0] => r.extend(hex(FIRST)),
                    [9, 2] => r.extend(hex(VIN)),
                    [3] => {
                        // Synthetic 7E9 reply, one stored DTC. No response from 7E8.
                        let mut frame = hex(FIRST);
                        frame[31] = 0xe9;
                        frame[32..].copy_from_slice(&[4, 0x43, 1, 4, 1, 0, 0, 0]);
                        r.extend(frame);
                    }
                    _ => {}
                }
            }
            if op == 8 && word(b, 4) == ISO && self.fault.starts_with("monitor") {
                // Script distinct adapter ticks in successive response windows.
                let mut offset = 0;
                while offset < r.len() {
                    if word(&r, offset + 8) == 9 {
                        let stamp = if self.fault == "monitor timestamp" {
                            0
                        } else {
                            self.reads.len() as u32 * 1_400_000
                        };
                        r[offset + 20..offset + 24].copy_from_slice(&stamp.to_le_bytes());
                    }
                    offset += word(&r, offset) as usize + 4;
                }
            }
            for part in r.chunks(13) {
                self.queue.push_back(part.to_vec())
            }
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.queue.pop_front())
        }
    }
    impl Fake {
        fn incoming(node: u16, id: u32, data: &[u8]) -> Vec<u8> {
            let mut r = hex(FIRST);
            r[6..8].copy_from_slice(&node.to_le_bytes());
            r[17] = u8::from(id > 0x7ff);
            r[28..32].copy_from_slice(&id.to_be_bytes());
            r[32..].fill(0);
            r[32..32 + data.len()].copy_from_slice(data);
            r
        }
        fn vehicle(&mut self, b: &[u8], r: &mut Vec<u8>) {
            let node = word(b, 4);
            let target = u32::from_be_bytes(b[28..32].try_into().unwrap());
            let ext = target > 0x7ff;
            assert_eq!(long(b, 16), if ext { 0x100 } else { 0 });
            assert_eq!(long(b, 24), 12);
            assert_eq!(
                self.id,
                if ext {
                    0x18daf100 | ((target >> 8) & 255)
                } else {
                    target + 8
                }
            );
            self.reads.push(b[32..].to_vec());
            if self.missing_done {
                return;
            }
            let mut done = hex("1400f251000001060a000b0001000000060100001c0a5c00");
            done[6..8].copy_from_slice(&b[4..6]);
            done[10..12].copy_from_slice(&b[10..12]);
            if self.fault == "status" {
                done[16] = 5
            }
            r.extend(done);
            let respond =
                |r: &mut Vec<u8>, bytes: &[u8]| r.extend(Self::incoming(node, self.id, bytes));
            match &b[32..] {
                [3, 0x22, 0xf1, 0x90, 0, 0, 0, 0] => {
                    if self.fault == "negative" || (self.fault == "mixed" && self.id == 0x18daf12a)
                    {
                        respond(r, &[3, 0x7f, 0x22, 0x31]);
                        return;
                    }
                    if self.fault == "silent" || (self.fault == "mixed" && self.id == 0x18daf119) {
                        return;
                    }
                    if self.fault == "pending" {
                        respond(r, &[3, 0x7f, 0x22, 0x78]);
                    }
                    if self.fault == "wrong service" {
                        respond(r, &[0x10, 20, 0x62, 0xf1, 0x91, 65, 66, 67]);
                        return;
                    }
                    self.vin = if ext {
                        b"SALLMAM738A123456".to_vec()
                    } else {
                        b"SALMF1E40AA123456".to_vec()
                    };
                    if self.fault == "other" {
                        self.vin[0] = b'X'
                    }
                    if (self.fault == "changed" && self.reads.len() > 1)
                        || (self.fault == "changed bus" && node == MS)
                    {
                        self.vin[16] = b'7'
                    }
                    let length = if self.fault.starts_with("pcm padded") {
                        27
                    } else {
                        20
                    };
                    let mut frame = vec![0x10, length, 0x62, 0xf1, 0x90];
                    frame.extend(&self.vin[..3]);
                    respond(r, &frame);
                    self.stage = 1;
                }
                [0x30, 0, 0, 0, 0, 0, 0, 0] if self.stage == 1 => {
                    let mut part = vec![if self.fault == "sequence" { 0x22 } else { 0x21 }];
                    part.extend(&self.vin[3..10]);
                    respond(r, &part);
                    part[0] = 0x22;
                    part[1..].copy_from_slice(&self.vin[10..17]);
                    respond(r, &part);
                    if self.fault.starts_with("pcm padded") {
                        let tail = u8::from(self.fault == "pcm padded bad tail");
                        respond(r, &[0x23, 0, 0, 0, 0, 0, 0, tail]);
                    }
                    self.stage = 2;
                    if let Some(control) = &self.stop_after_vin {
                        control.stop();
                    }
                }
                [3, 0x19, 2, 0xaf, 0, 0, 0, 0] if self.stage == 2 => {
                    if self.fault == "mixed" && self.id == 0x18daf12b {
                        respond(r, &[3, 0x59, 2, 0xaf]);
                        return;
                    }
                    if self.fault == "mixed" && self.id == 0x18daf180 {
                        respond(r, &[3, 0x7f, 0x19, 0x31]);
                        return;
                    }
                    respond(r, &[0x10, 11, 0x59, 2, 0x7f, 0x9a, 0x85, 0x96]);
                    self.stage = 3;
                }
                [0x30, 0, 0, 0, 0, 0, 0, 0] if self.stage == 3 => {
                    respond(r, &[0x21, 0x28, 0xc1, 0x21, 0, 0x68]);
                    self.stage = 0;
                }
                _ => panic!("Unexpected CAN request: {b:02X?}"),
            }
        }
    }
    #[test]
    fn both_buses_and_widths() {
        for (bus, ids, label, open, pins) in [
            (
                Bus::Ms11,
                vec![0x726],
                "ms0 720#",
                "0000001048e80100",
                "01000000030000000b000000",
            ),
            (
                Bus::Hs11,
                vec![0x7b4, 0x756, 0x726, 0x7e0],
                "hs0 720#",
                "0000001020a10700",
                "01000000060000000e000000",
            ),
            (
                Bus::Ms29,
                vec![0x18da52f1, 0x18da80f1, 0x18dad8f1],
                "ms0 18DAF110#",
                "0001001048e80100",
                "01000000030000000b000000",
            ),
            (
                Bus::Hs29,
                vec![0x18da2af1, 0x18da10f1],
                "hs0 18DAF110#",
                "0001001020a10700",
                "01000000060000000e000000",
            ),
        ] {
            let mut f = Fake::default();
            let (note, log) = exchange(&mut f, Mode::Listen(bus));
            assert!(
                note.contains("1 received") && log.contains(label),
                "{note} {log}"
            );
            assert!(!f.ops.contains(&8));
            let addr = if label.starts_with("ms") {
                0x1501
            } else {
                0x0501
            };
            for (op, data) in [(6, open), (0x12, pins)] {
                let b = f.requests.iter().find(|b| word(b, 8) == op).unwrap();
                assert_eq!(word(b, 4), addr);
                assert_eq!(b[16..], hex(data));
            }
            let mut d = Fake {
                fault: "pending",
                ..Default::default()
            };
            let (note, log) = exchange(&mut d, Mode::Discover(bus));
            assert!(!note.contains("Incomplete"), "{note}");
            let a = crate::analyze(log);
            assert_eq!(a.faults.len(), 2 * ids.len(), "{note}");
            assert_eq!(a.faults[0].code, "B1A85-96");
            assert_eq!(a.vins.len(), 1);
            assert_eq!(a.damaged, 0);
            assert_eq!(d.reads.len(), 4 * ids.len());
            assert_eq!(
                d.requests
                    .iter()
                    .filter(|b| word(b, 8) == 8 && b[33] == 0x22)
                    .map(|b| u32::from_be_bytes(b[28..32].try_into().unwrap()))
                    .collect::<Vec<_>>(),
                ids
            );
            assert!(d.ops.ends_with(&[7, 5]));
        }
    }
    #[test]
    fn only_a_matching_vin_allows_fault_reads() {
        for reason in [
            "negative",
            "silent",
            "wrong service",
            "other",
            "sequence",
            "no tx",
            "changed",
        ] {
            let mut f = Fake {
                fault: reason,
                missing_done: reason == "no tx",
                ..Default::default()
            };
            let (note, _) = exchange(&mut f, Mode::Discover(Bus::Hs29));
            let faults = f.reads.iter().filter(|q| q[1] == 0x19).count();
            assert_eq!(faults, usize::from(reason == "changed"), "{reason} {note}");
            if matches!(reason, "wrong service" | "no tx") {
                assert_eq!(f.reads.len(), 1)
            }
            if matches!(reason, "sequence" | "wrong service" | "no tx" | "changed") {
                assert!(note.contains("Incomplete"), "{note}");
                assert!(f.ops.ends_with(&[14, 7, 5]), "{reason} {:?}", f.ops);
            } else {
                assert!(!note.contains("Incomplete"), "{note}");
                assert!(f.ops.ends_with(&[14, 12, 7, 5]), "{reason} {:?}", f.ops);
            }
            assert_eq!(
                f.ops.iter().filter(|o| **o == 13).count(),
                f.ops.iter().filter(|o| **o == 14).count()
            );
        }
    }
    #[test]
    fn survey_both_networks() {
        for (year, hs, ms) in [
            (
                2008,
                &[
                    0x2a, 0x10, 0x18, 0x19, 0x1a, 0x1c, 0x20, 0x2b, 0x32, 0x58, 0x5a, 0x60, 0x70,
                ][..],
                &[0x80, 0x6d, 0x99, 0x9c, 0xba, 0xc0, 0xda][..],
            ),
            (
                2010,
                &[
                    0x756, 0x7e0, 0x720, 0x737, 0x760, 0x761, 0x765, 0x792, 0x795, 0x7d3, 0x7e1,
                ][..],
                &[0x727, 0x705, 0x766, 0x776, 0x785][..],
            ),
        ] {
            let mut f = Fake::default();
            let (note, log) = exchange(
                &mut f,
                Mode::Survey(
                    year,
                    if year < 2010 { "3.6 TDV8" } else { "5.0 V8 SC" }.into(),
                    Default::default(),
                ),
            );
            let count = hs.len() + ms.len();
            assert!(
                note.contains(&format!("{count} VIN matches · {count} fault replies")),
                "{note}"
            );
            assert!(note.ends_with("Other responses unknown.\n"));
            let channels = f
                .requests
                .iter()
                .filter(|r| matches!(word(r, 8), 6 | 7))
                .map(|r| (word(r, 4), word(r, 8)))
                .collect::<Vec<_>>();
            assert_eq!(channels, [(CAN, 6), (CAN, 7), (MS, 6), (MS, 7)]);
            assert_eq!(f.ops.last(), Some(&5));
            let sent = f
                .requests
                .iter()
                .filter(|r| word(r, 8) == 8)
                .collect::<Vec<_>>();
            assert_eq!(sent.len(), count * 4);
            for (i, &id) in hs.iter().chain(ms).enumerate() {
                let request = if year < 2010 {
                    0x18da00f1u32 | (id << 8)
                } else {
                    id
                };
                for (j, &payload) in [
                    "0322f19000000000",
                    "3000000000000000",
                    "031902af00000000",
                    "3000000000000000",
                ]
                .iter()
                .enumerate()
                {
                    let b = sent[4 * i + j];
                    assert_eq!(word(b, 4), if i < hs.len() { CAN } else { MS });
                    assert_eq!(b[28..32], request.to_be_bytes());
                    assert_eq!(b[32..], hex(payload));
                }
            }
            let a = crate::analyze(log);
            assert_eq!(a.faults.len(), 2 * count);
            assert_eq!(a.damaged, 0);
            assert_eq!(a.responders.len(), count);
        }
    }

    #[test]
    fn survey_requires_identity_and_clean_channel_switch() {
        for (fault, year, vin_requests, fault_requests, opened, why) in [
            ("silent", 2007, 2, 0, 1, "Remaining routes skipped"),
            (
                "silent",
                2008,
                20,
                0,
                2,
                "No matching VIN from any candidate",
            ),
            ("negative", 2010, 2, 0, 1, "Remaining routes skipped"),
            ("other", 2008, 1, 0, 1, "Unknown VIN"),
            ("", 2007, 1, 0, 1, "wrong model year"),
            ("changed", 2008, 2, 1, 1, "Conflicting VIN"),
            ("changed bus", 2008, 14, 13, 2, "Conflicting VIN"),
            ("power loss", 2008, 1, 0, 1, "Missing vehicle power"),
            ("status", 2008, 1, 0, 1, "0105"),
            ("hs close", 2010, 11, 11, 1, "MS skipped"),
            ("sequence", 2008, 1, 0, 1, "Unexpected ISO-TP sequence"),
        ] {
            let mut f = Fake {
                fault,
                ..Default::default()
            };
            let (note, _) = exchange(
                &mut f,
                Mode::Survey(
                    year,
                    if year < 2010 { "3.6 TDV8" } else { "5.0 V8 SC" }.into(),
                    Default::default(),
                ),
            );
            assert!(
                note.contains("Incomplete") && note.contains(why),
                "{fault} {note}"
            );
            assert_eq!(
                f.reads.iter().filter(|q| q[1] == 0x22).count(),
                vin_requests,
                "{fault}"
            );
            assert_eq!(
                f.reads.iter().filter(|q| q[1] == 0x19).count(),
                fault_requests,
                "{fault}"
            );
            assert_eq!(f.ops.iter().filter(|o| **o == 6).count(), opened);
            assert_eq!(f.ops.last(), Some(&5));
            assert_eq!(
                f.ops.iter().filter(|o| **o == 13).count(),
                f.ops.iter().filter(|o| **o == 14).count()
            );
        }
    }
    #[test]
    fn survey_stop_before_next_request() {
        let control = std::sync::Arc::new(SurveyControl::default());
        let mut f = Fake {
            stop_after_vin: Some(control.clone()),
            ..Default::default()
        };
        let (note, log) = exchange(
            &mut f,
            Mode::Survey(2008, "3.6 TDV8".into(), control.clone()),
        );
        assert!(note.contains("Stopped by operator"));
        assert_eq!(f.reads.len(), 2);
        assert!(f.ops.ends_with(&[14, 7, 5]));
        assert_eq!(crate::analyze(log).vins.len(), 1);
        assert_eq!(control.progress(), 1);
    }
    #[test]
    fn survey_wrong_engine() {
        let mut f = Fake::default();
        let (note, _) = exchange(
            &mut f,
            Mode::Survey(2008, "4.4 V8 AJ".into(), Default::default()),
        );
        assert!(note.contains("engine mismatch"));
        assert_eq!(f.reads.len(), 2);
        assert!(f.ops.ends_with(&[14, 7, 5]));
    }
    #[test]
    fn survey_serial_stream() {
        use serialport::{SerialPort, TTYPort};
        use std::io::{Read, Write};
        let (mut peer, host) = TTYPort::pair().unwrap();
        peer.set_timeout(Duration::from_secs(3)).unwrap();
        let other = std::thread::spawn(move || {
            let mut f = Fake::default();
            for _ in 0..300 {
                let mut header = [0; 4];
                peer.read_exact(&mut header).unwrap();
                let n = word(&header, 0);
                assert!((12..=48).contains(&n));
                assert_eq!(word(&header, 2), n ^ 0x51e6);
                let mut b = header.to_vec();
                b.resize(4 + usize::from(n), 0);
                peer.read_exact(&mut b[4..]).unwrap();
                f.send(&b).unwrap();
                for chunk in f.queue.drain(..) {
                    peer.write_all(&chunk).unwrap()
                }
                if word(&b, 8) == 5 {
                    break;
                }
            }
            assert_eq!(f.ops[0], 0x109);
            assert_eq!(f.ops.last(), Some(&5));
            assert_eq!(f.reads.len(), 80);
            peer
        });
        let (note, log) = crate::mongoose::serial_survey_test(
            host,
            Mode::Survey(2008, "3.6 TDV8".into(), Default::default()),
        );
        drop(other.join().unwrap());
        assert!(note.contains("20 VIN matches · 20 fault replies"), "{note}");
        let a = crate::analyze(log);
        assert_eq!(a.uds_sources.len(), 20);
        assert!(
            a.uds_sources
                .iter()
                .all(|r| r.last_record_count == Some(2) && r.module_candidate.is_some())
        );
    }
    #[test]
    fn survey_mixed_results() {
        let mut f = Fake {
            fault: "mixed",
            ..Default::default()
        };
        let (note, log) = exchange(
            &mut f,
            Mode::Survey(2008, "3.6 TDV8".into(), Default::default()),
        );
        assert!(
            note.contains("20 candidates · 18 VIN matches · 17 fault replies · 32 records"),
            "{note}"
        );
        assert!(note.contains("No response in window"));
        assert!(note.contains("Negative response 31"));
        assert!(note.contains("0 UDS records"));
        let a = crate::analyze(log);
        assert_eq!(a.faults.len(), 32);
        assert_eq!(a.responders.len(), 19);
        assert_eq!(a.damaged, 0);
    }
    #[test]
    fn reference_bytes() {
        assert_eq!(
            request(1, 0x100, 1, &[]),
            hex("0c00ea51010000000001010000000000")
        );
        assert_eq!(
            request(
                ISO,
                8,
                11,
                &[64, 0, 0, 0, 232, 3, 0, 0, 6, 0, 0, 0, 0, 0, 7, 223, 9, 2]
            ),
            hex("1e00f8510106000008000b000100000040000000e803000006000000000007df0902")
        );
    }
    #[test]
    fn replay() {
        let mut f = Fake::default();
        let (note, log) = exchange(&mut f, Mode::Obd);
        assert!(note.contains("4 received"), "{note}");
        let a = crate::analyze(log);
        // Upstream replaced the identifier with REDACTEDVIN000000 (contains I).
        assert!(a.vins.is_empty());
        assert_eq!(a.packets[1].bytes, b"\x49\x02\x01REDACTEDVIN000000");
        assert_eq!(a.damaged, 0);
        assert_eq!(a.skipped, 1);
        assert!(a.events[0].contains("983BA013"));
        assert_eq!(
            f.ops,
            [256, 265, 3, 265, 12, 6, 18, 13, 8, 12, 8, 12, 12, 14, 7, 5]
        );
        assert_eq!(f.reads, [vec![1, 0], vec![9, 2]]);
        let mut passive = Fake::default();
        exchange(&mut passive, Mode::Listen(Bus::Hs11));
        assert!(!passive.ops.contains(&8));
    }
    #[test]
    fn monitor_advertised_sources_and_cleanup() {
        let c = std::sync::Arc::new(MonitorControl::new());
        assert!(
            crate::monitor_capture(false, false, c.clone())
                .log
                .is_empty()
        );
        assert!(c.begin());
        assert!(!c.begin());
        let mut f = Fake {
            fault: "monitor",
            ..Default::default()
        };
        let (note, log) = exchange(&mut f, Mode::Monitor(c.clone()));
        assert!(!note.contains("Incomplete"), "{note}");
        let points = c.drain();
        assert_eq!(points.len(), 36);
        assert!(c.drain().is_empty());
        assert_eq!(crate::analyze(log).samples.len(), 36);
        assert_eq!(points[0].value, 800.);
        assert_eq!(points[1].value, 80.);
        assert!(points.iter().all(|r| r.source == "hs0 7E8"));
        assert_eq!(f.reads.len(), 37);
        assert_eq!(f.reads[0], [1, 0]);
        for pair in f.reads[1..].chunks_exact(2) {
            assert_eq!(pair, [vec![1, 12], vec![1, 5]]);
        }
        assert!(f.ops.ends_with(&[14, 14, 7, 5]));
    }
    #[test]
    fn monitor_rejects_unexpected_and_stops() {
        for reason in [
            "monitor wrong",
            "monitor duplicate",
            "monitor timestamp",
            "monitor mismatch",
            "monitor empty",
            "silent",
        ] {
            let c = std::sync::Arc::new(MonitorControl::new());
            let mut f = Fake {
                fault: reason,
                ..Default::default()
            };
            let (note, _) = exchange(&mut f, Mode::Monitor(c.clone()));
            assert!(note.contains("Incomplete"), "{note}");
            assert!(c.drain().is_empty());
            assert!(f.reads.len() <= 2);
            assert!(f.ops.ends_with(&[14, 14, 7, 5]));
        }
        let c = std::sync::Arc::new(MonitorControl::new());
        let mut f = Fake {
            fault: "monitor",
            stop_monitor: Some(c.clone()),
            ..Default::default()
        };
        let (note, _) = exchange(&mut f, Mode::Monitor(c.clone()));
        assert!(note.contains("Stopped by operator"));
        assert_eq!(c.drain().len(), 1);
        assert_eq!(f.reads.len(), 2);
        assert!(!c.begin());
        assert!(f.ops.ends_with(&[14, 14, 7, 5]));
    }
    #[test]
    fn services_and_timeout() {
        let mut f = Fake::default();
        let (note, log) = exchange(&mut f, Mode::Scan);
        assert!(
            note.contains("7DF [03] · 7E8 no decoded reply · 7E9 answered"),
            "{note}"
        );
        let a = crate::analyze(log);
        assert_eq!(a.faults[0].code, "P0401");
        assert_eq!(
            f.reads,
            [
                vec![9, 10],
                vec![3],
                vec![7],
                vec![10],
                vec![1, 5],
                vec![1, 12],
                vec![1, 13]
            ]
        );
        assert!(f.ops.ends_with(&[14, 14, 7, 5]));
        let mut silent = Fake {
            missing_done: true,
            ..Default::default()
        };
        let (note, _) = exchange(&mut silent, Mode::Scan);
        assert!(note.contains("unconfirmed"));
        assert_eq!(silent.reads.len(), 1);
        assert!(silent.ops.ends_with(&[14, 14, 7, 5]));
    }
    #[test]
    fn detached_pin8_never_starts_from_bootloader() {
        let mut f = Fake {
            fault: "bootloader state",
            ..Default::default()
        };
        let (note, log) = exchange(&mut f, Mode::CheckPin8);
        assert!(
            note.contains("requires running firmware") && log.is_empty(),
            "{note}"
        );
        assert_eq!(f.ops, [0x100, 0x109]);
    }
    #[test]
    fn bootloader_mismatch_stops_before_channel_open() {
        for fault in ["boot mismatch", "boot changed"] {
            let mut f = Fake {
                fault,
                ..Default::default()
            };
            let (note, log) = exchange(&mut f, Mode::Obd);
            assert!(note.contains("Incomplete") && log.is_empty(), "{note}");
            assert!(!f.ops.contains(&6) && !f.ops.contains(&8) && !f.ops.contains(&12));
            if fault == "boot mismatch" {
                assert_eq!(f.ops, [0x100, 0x109]);
            } else {
                assert_eq!(f.ops, [0x100, 0x109, 3, 0x109, 5]);
            }
        }
    }
    #[test]
    fn fail_closed() {
        for mut fake in [
            Fake {
                fw_bad: true,
                ..Default::default()
            },
            Fake {
                stale: true,
                ..Default::default()
            },
            Fake {
                power_lost: true,
                ..Default::default()
            },
            Fake {
                fail_at: 13,
                ..Default::default()
            },
        ] {
            let (note, log) = exchange(&mut fake, Mode::Obd);
            assert!(note.contains("Incomplete") && log.is_empty());
            assert!(!fake.ops.contains(&8));
            if fake.fail_at == 13 {
                assert!(fake.ops.ends_with(&[7, 5]))
            }
        }
        assert!(
            crate::jlr_capture("obd".into(), false)
                .note
                .contains("confirmation")
        );
        assert!(
            crate::jlr_capture("write".into(), true)
                .note
                .contains("Unsupported")
        );
    }
}
