//! One local operator-reviewed request at a time. This protocol carries no
//! adapter arguments, file paths or text for the operator to act on.
use crate::MAX_MONITOR_KEYS;
use crate::capture::{CALIBRATION_LIMIT, TELEMETRY_LIMIT};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    net::Shutdown,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

// Separate from the operator request vocabulary. A check cannot create a
// RelayRequest, carry an approval code or select any USB operation.
const CHECK: &[u8; 5] = b"?RR01";
const CHECK_REPLY: &str = concat!("!RR01", env!("RR_BUILD_VERSION"));

const LIMIT: usize = 8_388_608;
const MODULE_ACTIONS: [(u8, &str); 2] = [(b'N', "parts"), (b'Q', "archive")];
fn module_action(kind: u8) -> Option<&'static str> {
    MODULE_ACTIONS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, action)| *action)
}
const DS2_LIMIT: usize = 65_536;
// Lowercase q is distinct from the uppercase Q used by module archives.
const READINESS29: u8 = b'q';
const OBD29_LIMIT: usize = 16_384;
const CAL29_LIMIT: usize = 32_768;
const VIN29_LIMIT: usize = 4096;
const FAULT29_LIMIT: usize = 131_072;
// One fixed action byte and the four-byte review code. The app alone
// selects the independent reference, address, profile and transport.
const DS2_ACTIONS: [(u8, &str); 3] = [(b'H', "heater"), (b'Y', "body"), (b'R', "parking")];
fn ds2_action(kind: u8) -> Option<&'static str> {
    DS2_ACTIONS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, action)| *action)
}
// Header and up to nine Mode 02 response windows from two sources.
const FREEZE_LIMIT: usize = 4096;
// A whole recording can include 2,000,000 rows of at most 60 bytes
// plus a single header, markers and footer. Only a typed review can use it.
pub(crate) const TIMELINE_LIMIT: usize = 128 * 1024 * 1024;
// Snapshot flags use only bits 0 (raw) and 1 (synthetic). A board result
// has a separate, fixed wire format and can never carry a recording.
const BOARD_REPLY: u8 = 4;
const ADAPTER_REPLY: u8 = 5;
const LISTEN_REQUEST: u8 = b'l';
const LISTEN_REPLY: u8 = 6;
#[cfg(any(test, feature = "mcp"))]
const LISTEN_BYTES: usize = 8;

// Frames and distinct identifiers on HS, then MS. The local recording never
// crosses the socket as part of this grant, even when both buses are silent.
fn valid_reception(counts: [u16; 4]) -> bool {
    u32::from(counts[0]) + u32::from(counts[2]) <= 50_000
        && counts.chunks_exact(2).all(|pair| {
            let (frames, ids) = (pair[0], pair[1]);
            ids <= frames && (frames == 0) == (ids == 0)
        })
}

const ADAPTER_REQUEST: u8 = b'u';
// B and W carried no USB observation. Neither may start a review.
const BOARD_REQUEST: u8 = b'U';
const BOARD_HEADER: usize = 5 + std::mem::size_of::<crate::mongoose::BoardMatch>();
const _: () = assert!(BOARD_HEADER <= MAX_HEADER);
pub(crate) const BOARD_BYTES: usize = 14;
const REQUEST: Duration = Duration::from_secs(300);
const GRANT: Duration = Duration::from_secs(900);

fn endpoint(home: &Path, create: bool) -> io::Result<PathBuf> {
    let dir = home.join(".rr-diagnostics");
    if create
        && let Err(e) = fs::DirBuilder::new().mode(0o700).create(&dir)
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    let meta = dir.symlink_metadata()?;
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: POSIX geteuid takes no arguments and cannot fail.
    if !meta.is_dir() || meta.uid() != unsafe { geteuid() } || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other(
            "Expected a private .rr-diagnostics directory owned by this user",
        ));
    }
    Ok(dir.join("v1.sock"))
}
// Only a model profile and catalogue keys cross the socket. The Mac app
// resolves them independently against its private, verified copy.
// M retains one key. G adds a total count after the five-byte request header.
// An older app rejects G outright, so it cannot approve just the first key.
const MAX_HEADER: usize = 5 + 1 + 3 + 4 * MAX_MONITOR_KEYS;
const ENGINES: [&str; 6] = [
    "3.6 TDV8",
    "4.4 V8 AJ",
    "4.2 V8 SC",
    "5.0 V8",
    "5.0 V8 SC",
    "4.4 TDV8",
];
#[derive(Clone, uniffi::Record)]
pub struct RelayMeasurement {
    pub year: u16,
    pub engine: String,
    pub key: u32,
    pub additional_keys: Vec<u32>,
}
impl RelayMeasurement {
    fn valid(&self) -> bool {
        self.key < 6837
            && self.additional_keys.len() < MAX_MONITOR_KEYS
            && self
                .additional_keys
                .iter()
                .enumerate()
                .all(|(i, k)| *k < 6837 && *k != self.key && !self.additional_keys[..i].contains(k))
            && self.year >= 2007
            && crate::profiles()
                .iter()
                .any(|p| p.year == self.year && p.engine == self.engine)
    }

    fn decode(b: &[u8]) -> Option<Self> {
        let year = u16::from_be_bytes(b.get(..2)?.try_into().ok()?);
        let engine = ENGINES.get(usize::from(*b.get(2)?))?.to_string();
        let key = u32::from_be_bytes(b.get(3..7)?.try_into().ok()?);
        let (extra, rest) = b[7..].as_chunks::<4>();
        if !rest.is_empty() {
            return None;
        }
        let selection = Self {
            year,
            engine,
            key,
            additional_keys: extra.iter().copied().map(u32::from_be_bytes).collect(),
        };
        selection.valid().then_some(selection)
    }
}
#[derive(Clone, uniffi::Record)]
pub struct RelayRequest {
    pub id: u64,
    pub code: String,
    pub survey: bool,
    pub board: bool,
    pub adapter_check: bool,
    pub listen29: bool,
    pub vin_search: bool,
    pub inspection: bool,
    pub address: bool,
    pub media: bool,
    pub freeze: bool,
    pub calibration: bool,
    pub obd29: bool,
    pub readiness29: bool,
    pub fault29: bool,
    pub cal29: bool,
    pub vin29: bool,
    pub freeze29: bool,
    pub ds2: String,
    pub module_read: String,
    pub telemetry: bool,
    pub telemetry29: bool,
    pub timeline: bool,
    pub measurement: Option<RelayMeasurement>,
    pub shared: bool,
}
struct Peer {
    socket: UnixStream,
    header: [u8; MAX_HEADER],
    used: usize,
    deadline: Instant,
    request: Option<RelayRequest>,
    listening: bool,
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
impl Peer {
    fn update(&mut self, id: u64) -> bool {
        if Instant::now() >= self.deadline {
            return false;
        }
        if self.request.is_none() {
            loop {
                let need = match self.header[0] {
                    BOARD_REQUEST | ADAPTER_REQUEST | LISTEN_REQUEST => BOARD_HEADER,
                    b'M' => 12,
                    b'G' if self.used < 6 => 6,
                    b'G' => {
                        let count = usize::from(self.header[5]);
                        if !(2..=MAX_MONITOR_KEYS).contains(&count) {
                            return false;
                        }
                        6 + 3 + 4 * count
                    }
                    _ => 5,
                };
                if self.used == need {
                    break;
                }
                match self.socket.read(&mut self.header[self.used..need]) {
                    Ok(0) => return false,
                    Ok(n) => self.used += n,
                    Err(e) => return e.kind() == ErrorKind::WouldBlock,
                }
            }
            if &self.header[..self.used] == CHECK {
                // A short write or a busy socket is a failed check. Never
                // retain the connection or turn trailing bytes into a request.
                let _ = self.socket.write_all(CHECK_REPLY.as_bytes());
                return false;
            }
            let ds2 = ds2_action(self.header[0]);
            let module = module_action(self.header[0]);
            let measurement = match self.header[0] {
                _ if ds2.is_some() || module.is_some() => None,
                b'C' | b'S' | BOARD_REQUEST | ADAPTER_REQUEST | LISTEN_REQUEST | b'V' | b'I'
                | b'D' | b'A' | b'F' | b'K' | b'E' | READINESS29 | b'J' | b'L' | b'O' | b'Z'
                | b'P' | b'X' | b'T' => None,
                b'M' | b'G' => {
                    let start = if self.header[0] == b'G' { 6 } else { 5 };
                    let Some(m) = RelayMeasurement::decode(&self.header[start..self.used]) else {
                        return false;
                    };
                    Some(m)
                }
                _ => return false,
            };
            self.request = Some(RelayRequest {
                id,
                code: format!(
                    "{:08X}",
                    u32::from_be_bytes(self.header[1..5].try_into().unwrap())
                ),
                measurement,
                survey: self.header[0] == b'S',
                board: matches!(
                    self.header[0],
                    BOARD_REQUEST | ADAPTER_REQUEST | LISTEN_REQUEST
                ),
                adapter_check: self.header[0] == ADAPTER_REQUEST,
                listen29: self.header[0] == LISTEN_REQUEST,
                vin_search: self.header[0] == b'V',
                inspection: self.header[0] == b'I',
                address: self.header[0] == b'D',
                media: self.header[0] == b'A',
                freeze: self.header[0] == b'F',
                calibration: self.header[0] == b'K',
                obd29: self.header[0] == b'E',
                readiness29: self.header[0] == READINESS29,
                fault29: self.header[0] == b'J',
                cal29: self.header[0] == b'L',
                vin29: self.header[0] == b'O',
                freeze29: self.header[0] == b'Z',
                ds2: ds2.unwrap_or_default().into(),
                module_read: module.unwrap_or_default().into(),
                telemetry: self.header[0] == b'P',
                telemetry29: self.header[0] == b'X',
                timeline: self.header[0] == b'T',
                shared: false,
            });
            self.deadline = Instant::now() + REQUEST;
        }
        // EOF, extra traffic or any failure cancels the request.
        matches!(self.socket.read(&mut [0]),Err(e) if e.kind()==ErrorKind::WouldBlock)
    }
}
struct Listener {
    _lock: File,
    path: PathBuf,
    listener: UnixListener,
    peer: Option<Peer>,
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
impl Listener {
    fn bind(home: &Path) -> io::Result<Self> {
        let path = endpoint(home, true)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .mode(0o600)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Another copy may already be listening"))?;
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_socket())
        {
            fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            _lock: lock,
            path,
            listener,
            peer: None,
        })
    }
    fn poll(&mut self, id: &mut u64) -> Option<RelayRequest> {
        // A client can release and request again between UI ticks.
        if self.peer.as_mut().is_some_and(|p| !p.update(*id)) {
            self.peer = None;
        }
        // Bound each UI tick even if another local process floods the queue.
        for _ in 0..8 {
            let Ok((socket, _)) = self.listener.accept() else {
                break;
            };
            if self.peer.is_none() && socket.set_nonblocking(true).is_ok() {
                *id += 1;
                self.peer = Some(Peer {
                    socket,
                    header: [0; MAX_HEADER],
                    used: 0,
                    deadline: Instant::now() + Duration::from_secs(3),
                    request: None,
                    listening: false,
                });
            }
        }
        if !self.peer.as_mut()?.update(*id) {
            self.peer = None;
            return None;
        }
        self.peer.as_ref()?.request.clone()
    }
}

#[derive(Default, uniffi::Record)]
pub struct ListenResult {
    pub log: String,
    pub error: String,
    pub shared: bool,
}

#[derive(Default, uniffi::Object)]
pub struct AppRelay(Mutex<(Option<Listener>, u64)>);
#[uniffi::export]
impl AppRelay {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn start(&self, home: String) -> String {
        let mut state = self.0.lock().unwrap();
        if state.0.is_none() {
            match Listener::bind(Path::new(&home)) {
                Ok(listener) => state.0 = Some(listener),
                Err(e) => return e.to_string(),
            }
        }
        String::new()
    }
    pub fn stop(&self) {
        self.0.lock().unwrap().0 = None;
    }
    pub fn poll(&self) -> Option<RelayRequest> {
        let (listener, seq) = &mut *self.0.lock().unwrap();
        listener.as_mut()?.poll(seq)
    }
    pub fn dismiss(&self, id: u64) {
        if let (Some(listener), seq) = &mut *self.0.lock().unwrap()
            && *seq == id
        {
            listener.peer = None;
        }
    }
    pub fn share(&self, id: u64, confirmed: bool, raw: bool, synthetic: bool, log: String) -> bool {
        if !confirmed || log.is_empty() || log.len() > LIMIT {
            return false;
        }
        let flags = (raw as u8) | ((synthetic as u8) << 1);
        self.deliver(id, Delivery::Snapshot(flags, log.into_bytes()))
    }
    pub fn share_timeline(
        &self,
        id: u64,
        confirmed: bool,
        review: Arc<crate::TimelineReview>,
    ) -> bool {
        confirmed
            && id == review.id
            && (1..=TIMELINE_LIMIT).contains(&review.bytes.len())
            && self.deliver(id, Delivery::Timeline(review))
    }
    // Copy only the matching outstanding observation. Never hold the relay
    // lock while the device and serial inventory are queried.
    pub fn review_board(&self, id: u64, serial: bool) -> Option<Arc<crate::BoardCheck>> {
        let (binding, setup) = self.board_binding(id)?;
        if setup && !serial {
            return None;
        }
        Some(crate::mongoose::review_board(id, serial, binding, setup))
    }
    pub fn listen_29(&self, id: u64, confirmed: bool) -> ListenResult {
        let Some(binding) = self.claim_listen(id, confirmed) else {
            return ListenResult {
                error: "Request expired, already used or unconfirmed.".into(),
                ..Default::default()
            };
        };
        // Do not block revocation while waiting for the adapter.
        let current = || {
            self.poll()
                .is_some_and(|r| r.id == id && r.listen29 && !r.shared)
        };
        match crate::mongoose::listen_29(binding, current) {
            Ok((log, counts)) => {
                let shared = self.deliver(id, Delivery::Reception(counts));
                if !shared {
                    self.dismiss(id);
                }
                ListenResult {
                    log,
                    shared,
                    ..Default::default()
                }
            }
            Err(error) => {
                // A failed attempt can never be reported as two silent buses.
                self.dismiss(id);
                ListenResult {
                    error,
                    ..Default::default()
                }
            }
        }
    }

    pub fn share_board(
        &self,
        id: u64,
        confirmed: bool,
        report: std::sync::Arc<crate::BoardReport>,
    ) -> bool {
        if !confirmed || report.request_id != id {
            return false;
        }
        let bytes = report.payload();
        bytes.len() == BOARD_BYTES && self.deliver(id, Delivery::Board(bytes, report.setup))
    }
}

// The reader and the writer share a nonblocking file description. Changing
// O_NONBLOCK here could stall the Mac UI during its request/revocation check.
// Wait for the socket to drain instead of sleeping once per small send buffer.
fn writable(socket: &UnixStream, until: Instant) -> bool {
    use std::os::fd::AsRawFd;
    let mut entry = libc::pollfd {
        fd: socket.as_raw_fd(),
        events: libc::POLLOUT,
        revents: 0,
    };
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        let timeout = left.as_millis().clamp(1, i32::MAX as u128) as i32;
        // SAFETY: entry is one writable pollfd and socket stays open for this call.
        let n = unsafe { libc::poll(&mut entry, 1, timeout) };
        if n < 0 && io::Error::last_os_error().kind() == ErrorKind::Interrupted {
            continue;
        }
        return n > 0 && entry.revents == libc::POLLOUT;
    }
    false
}

enum Delivery {
    Snapshot(u8, Vec<u8>),
    Board(Vec<u8>, bool),
    Reception([u16; 4]),
    Timeline(Arc<crate::TimelineReview>),
}

impl AppRelay {
    fn claim_listen(&self, id: u64, confirmed: bool) -> Option<crate::mongoose::BoardMatch> {
        if !confirmed {
            return None;
        }
        let (listener, seq) = &mut *self.0.lock().unwrap();
        let listener = listener.as_mut()?;
        let request = listener.poll(seq)?;
        if request.id != id || !request.listen29 || request.shared {
            return None;
        }
        let peer = listener.peer.as_mut()?;
        if peer.listening {
            return None;
        }
        peer.listening = true;
        peer.header[5..BOARD_HEADER].try_into().ok()
    }

    fn board_binding(&self, id: u64) -> Option<(crate::mongoose::BoardMatch, bool)> {
        let (listener, seq) = &mut *self.0.lock().unwrap();
        let listener = listener.as_mut()?;
        let request = listener.poll(seq)?;
        if request.id != id || !request.board || request.listen29 || request.shared {
            return None;
        }
        Some((
            listener.peer.as_ref()?.header[5..BOARD_HEADER]
                .try_into()
                .ok()?,
            request.adapter_check,
        ))
    }

    fn deliver(&self, id: u64, delivery: Delivery) -> bool {
        let (Some(listener), seq) = &mut *self.0.lock().unwrap() else {
            return false;
        };
        let Some(request) = listener.poll(seq) else {
            return false;
        };
        if request.id != id || request.shared {
            return false;
        }
        let (flags, bytes) = match delivery {
            Delivery::Timeline(review) if request.timeline => (1, review.bytes.clone()),
            Delivery::Reception(counts)
                if request.listen29
                    && valid_reception(counts)
                    && listener.peer.as_ref().is_some_and(|p| p.listening) =>
            {
                (
                    LISTEN_REPLY,
                    Arc::new(counts.into_iter().flat_map(u16::to_be_bytes).collect()),
                )
            }
            Delivery::Board(bytes, setup)
                if request.board
                    && !request.listen29
                    && request.adapter_check == setup
                    && listener
                        .peer
                        .as_ref()
                        .is_some_and(|p| p.header[5..7] == bytes[1..3]) =>
            {
                (
                    if setup { ADAPTER_REPLY } else { BOARD_REPLY },
                    Arc::new(bytes),
                )
            }
            Delivery::Snapshot(flags, bytes) if !request.board && !request.timeline => {
                (flags, Arc::new(bytes))
            }
            _ => return false,
        };
        if !request.module_read.is_empty()
            && (flags != 0
                || bytes.len() > crate::capture::module_read::LIMIT
                || !std::str::from_utf8(&bytes).is_ok_and(|log| {
                    crate::capture::module_read::checked(&request.module_read, log.into()).is_some()
                }))
        {
            return false;
        }
        if !request.ds2.is_empty()
            && (flags != 0
                || bytes.len() > DS2_LIMIT
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::ds2_recording(log, &request.ds2)))
        {
            return false;
        }
        if request.freeze
            && (flags & 1 != 0
                || bytes.len() > FREEZE_LIMIT
                || !std::str::from_utf8(&bytes).is_ok_and(crate::capture::freeze_log))
        {
            return false;
        }
        if request.calibration
            && (flags & 1 != 0
                || bytes.len() > CALIBRATION_LIMIT
                || !std::str::from_utf8(&bytes).is_ok_and(crate::capture::calibration_log))
        {
            return false;
        }
        if request.obd29
            && (!matches!(flags, 0 | 2)
                || !(1..=OBD29_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::emissions_log(log.to_owned())))
        {
            return false;
        }
        if request.readiness29
            && (!matches!(flags, 0 | 2)
                || !(1..=OBD29_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::readiness29_log(log.to_owned())))
        {
            return false;
        }
        if request.telemetry29
            && (!matches!(flags, 0 | 2)
                || !(1..=OBD29_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::telemetry29_log(log.to_owned())))
        {
            return false;
        }
        if request.freeze29
            && (!matches!(flags, 0 | 2)
                || !(1..=FREEZE_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::freeze29_log(log.to_owned())))
        {
            return false;
        }
        if request.cal29
            && (!matches!(flags, 0 | 2)
                || !(1..=CAL29_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes).is_ok_and(|log| crate::cal29_log(log.to_owned())))
        {
            return false;
        }
        if request.vin29
            && (!matches!(flags, 0 | 2)
                || !(1..=VIN29_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes).is_ok_and(|log| crate::vin29_log(log.to_owned())))
        {
            return false;
        }
        if request.fault29
            && (!matches!(flags, 0 | 2)
                || !(1..=FAULT29_LIMIT).contains(&bytes.len())
                || !std::str::from_utf8(&bytes).is_ok_and(|log| crate::fault29_log(log.to_owned())))
        {
            return false;
        }
        if request.telemetry
            && (flags & 1 != 0
                || bytes.len() > TELEMETRY_LIMIT
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::telemetry_log(log.to_owned())))
        {
            return false;
        }
        if request.media
            && (flags & 1 != 0 || !std::str::from_utf8(&bytes).is_ok_and(crate::capture::media_log))
        {
            return false;
        }
        if let Some(m) = &request.measurement
            && (flags & 1 != 0
                || std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(crate::capture::measurement_count)
                    != Some(1 + m.additional_keys.len()))
        {
            return false;
        }
        // A quick survey may contain an interrupted run. It cannot grant an
        // address scan, which also asks for faults without a local VIN.
        if request.survey
            && (flags & 1 != 0
                || !std::str::from_utf8(&bytes).is_ok_and(crate::capture::survey_log))
        {
            return false;
        }
        if request.address
            && (flags & 1 != 0
                || !std::str::from_utf8(&bytes).is_ok_and(|log| crate::address_log(log.to_owned())))
        {
            return false;
        }
        if request.inspection
            && (flags & 1 != 0
                || !std::str::from_utf8(&bytes).is_ok_and(crate::capture::inspection_log))
        {
            return false;
        }
        if request.vin_search
            && (flags & 1 != 0
                || bytes.len() > 65536
                || !std::str::from_utf8(&bytes)
                    .is_ok_and(|log| crate::vehicle_match(log.to_owned()).is_some()))
        {
            return false;
        }
        let peer = listener.peer.as_mut().unwrap();
        let Ok(mut writer) = peer.socket.try_clone() else {
            return false;
        };
        peer.request.as_mut().unwrap().shared = true;
        peer.deadline = Instant::now() + GRANT;
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(if request.timeline { 20 } else { 5 });
            for mut part in [
                &[flags][..],
                &(bytes.len() as u32).to_be_bytes(),
                &bytes[..],
            ] {
                while !part.is_empty() {
                    if Instant::now() >= until {
                        let _ = writer.shutdown(Shutdown::Both);
                        return;
                    }
                    match writer.write(part) {
                        Ok(n) if n > 0 => part = &part[n..],
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) if e.kind() == ErrorKind::WouldBlock && writable(&writer, until) => {
                            continue;
                        }
                        _ => {
                            let _ = writer.shutdown(Shutdown::Both);
                            return;
                        }
                    }
                }
            }
        });
        true
    }
}

#[cfg(feature = "mcp")]
mod client;
#[cfg(feature = "mcp")]
pub use client::{AppClient, Mode01Evidence, SessionView};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_check_cannot_start_or_displace_a_review() {
        let dir = std::env::temp_dir().join(format!("rr-check-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |data: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(data).unwrap();
            socket
        };
        let mut check = open(b"?RR");
        assert!(relay.poll().is_none());
        check.write_all(b"01").unwrap();
        assert!(relay.poll().is_none());
        let mut answer = Vec::new();
        check.read_to_end(&mut answer).unwrap();
        assert_eq!(answer, CHECK_REPLY.as_bytes());
        for packet in [&b"?RR02"[..], b"?RR01C1234", b"?RR01U1234"] {
            let mut socket = open(packet);
            assert!(relay.poll().is_none());
            let mut bytes = vec![];
            let _ = socket.read_to_end(&mut bytes);
            assert!(
                bytes.is_empty() || (packet.starts_with(CHECK) && bytes == CHECK_REPLY.as_bytes())
            );
            assert!(relay.poll().is_none());
        }
        let _active = open(b"C1234");
        let req = relay.poll().unwrap();
        let mut other = open(CHECK);
        assert_eq!(relay.poll().unwrap().id, req.id);
        assert!(!matches!(other.read(&mut [0; 8]), Ok(1..)));
        assert!(!relay.poll().unwrap().shared);
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ds2_grant_is_scoped_to_one_complete_new_recording() {
        let dir = std::env::temp_dir().join(format!("rr-ds2-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |header: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(header).unwrap();
            socket
        };
        // Emulate the successful bench response shape only inside this socket test.
        let log = include_str!("../tests/fixtures/body.jsonl").replace("synthetic", "recording");
        let _extra = open(b"Y1234extra");
        assert!(relay.poll().is_none());
        let mut stale = 0;
        for (kind, action) in [(b'H', "heater"), (b'R', "parking"), (b'Y', "body")] {
            let mut socket = open(&[kind, 1, 2, 3, 4]);
            let req = relay.poll().unwrap();
            assert_eq!(req.ds2, action);
            assert_eq!(req.code, "01020304");
            assert!(
                !req.shared
                    && !req.board
                    && !req.timeline
                    && !req.survey
                    && !req.vin_search
                    && !req.inspection
                    && !req.address
                    && !req.media
                    && !req.freeze
                    && !req.calibration
                    && !req.obd29
                    && !req.fault29
                    && !req.cal29
                    && !req.telemetry
                    && req.measurement.is_none()
            );
            assert!(!relay.share(stale, true, false, false, log.clone()));
            assert!(!relay.share(req.id, false, false, false, log.clone()));
            assert!(!relay.share(req.id, true, true, false, log.clone()));
            assert!(!relay.share(req.id, true, false, true, log.clone()));
            for origin in ["incomplete", "synthetic", "reference"] {
                assert!(!relay.share(req.id, true, false, false, log.replace("recording", origin)));
            }
            assert!(!relay.poll().unwrap().shared);
            assert_eq!(
                relay.share(req.id, true, false, false, log.clone()),
                action == "body"
            );
            if action == "body" {
                assert!(!relay.share(req.id, true, false, false, log.clone()));
                let mut data = vec![0; log.len() + 5];
                socket.read_exact(&mut data).unwrap();
                assert_eq!(data[0], 0);
                assert_eq!(&data[5..], log.as_bytes());
            }
            stale = req.id;
            relay.dismiss(req.id);
            assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        }
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn telemetry29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "telemetry29",
            b"X1234",
            include_str!("../tests/fixtures/telemetry29.log"),
            OBD29_LIMIT,
        );
    }

    #[test]
    fn obd29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "obd29",
            b"E1234",
            include_str!("../tests/fixtures/obd29.log"),
            OBD29_LIMIT,
        );
    }

    #[test]
    fn readiness29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "readiness29",
            b"q1234",
            include_str!("../tests/fixtures/readiness29.log"),
            OBD29_LIMIT,
        );
    }

    #[test]
    fn freeze29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "freeze29",
            b"Z1234",
            include_str!("../tests/fixtures/freeze29.log"),
            FREEZE_LIMIT,
        );
    }

    #[test]
    fn cal29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "cal29",
            b"L1234",
            include_str!("../tests/fixtures/cal29.log"),
            CAL29_LIMIT,
        );
    }

    #[test]
    fn vin29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "vin29",
            b"O1234",
            include_str!("../tests/fixtures/vin29.log"),
            VIN29_LIMIT,
        );
    }

    #[test]
    fn fault29_grant_requires_approval_and_complete_rechecked_read() {
        check_emission_grant(
            "fault29",
            b"J1234",
            include_str!("../tests/fixtures/fault29.log"),
            FAULT29_LIMIT,
        );
    }

    fn check_emission_grant(name: &str, header: &[u8; 5], log: &str, limit: usize) {
        let dir = std::env::temp_dir().join(format!("rr-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |header: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(header).unwrap();
            socket
        };

        let mut extra = header.to_vec();
        extra.push(0);
        let _extra = open(&extra);
        assert!(relay.poll().is_none());
        let mut stale = 0;
        for synthetic in [true, false] {
            let mut socket = open(header);
            let req = relay.poll().unwrap();
            assert!(
                req.obd29 == (name == "obd29")
                    && req.readiness29 == (name == "readiness29")
                    && req.telemetry29 == (name == "telemetry29")
                    && req.fault29 == (name == "fault29")
                    && req.freeze29 == (name == "freeze29")
                    && req.cal29 == (name == "cal29")
                    && req.vin29 == (name == "vin29")
                    && !req.calibration
                    && !req.freeze
                    && !req.telemetry
                    && !req.timeline
                    && !req.survey
                    && !req.address
                    && !req.inspection
                    && !req.board
                    && !req.vin_search
                    && !req.media
                    && req.ds2.is_empty()
                    && req.module_read.is_empty()
                    && req.measurement.is_none()
                    && !req.shared
            );
            assert_eq!(req.code, "31323334");
            assert!(!relay.share(stale, true, false, synthetic, log.into()));
            assert!(!relay.share(req.id, false, false, synthetic, log.into()));
            assert!(!relay.share(req.id, true, true, synthetic, log.into()));
            if name != "telemetry29" {
                assert!(!relay.share(
                    req.id,
                    true,
                    false,
                    synthetic,
                    include_str!("../tests/fixtures/telemetry29.log").into()
                ));
            }
            if name != "readiness29" {
                assert!(!relay.share(
                    req.id,
                    true,
                    false,
                    synthetic,
                    include_str!("../tests/fixtures/readiness29.log").into()
                ));
            }
            let cross_grant = if name == "obd29" {
                include_str!("../tests/fixtures/fault29.log")
            } else {
                include_str!("../tests/fixtures/obd29.log")
            };
            for invalid in [
                cross_grant.to_owned(),
                include_str!("../tests/fixtures/identify.log").to_owned(),
                if name == "vin29" {
                    include_str!("../tests/fixtures/cal29.log").to_owned()
                } else {
                    include_str!("../tests/fixtures/vin29.log").to_owned()
                },
                include_str!("../tests/fixtures/obd-calibration.log").to_owned(),
                include_str!("../tests/fixtures/obd-telemetry.log").to_owned(),
                log.replace("hs0", "ms0"),
                log.replace(name, "obd"),
                log.replace("18DAF110", "7E8"),
                log.replacen(
                    match name {
                        "cal29" | "vin29" => "064900",
                        "freeze29" => "074200",
                        _ => "064100",
                    },
                    "0641FF",
                    1,
                ),
                log.replace(r#""operator_stop":false"#, r#""operator_stop":true"#),
                log.replace(
                    r#""cleanup_uncertain":false"#,
                    r#""cleanup_uncertain":true"#,
                ),
                log.replace(r#""incomplete":false"#, r#""incomplete":true"#),
                log.lines().take(2).collect::<Vec<_>>().join("\n"),
                format!("{log}(90) hs0 7E8#04410C0C80\n"),
                "x".repeat(limit + 1),
            ] {
                assert_ne!(invalid, log);
                assert!(!relay.share(req.id, true, false, synthetic, invalid));
            }
            assert!(!relay.poll().unwrap().shared);
            assert!(relay.share(req.id, true, false, synthetic, log.into()));
            assert!(!relay.share(req.id, true, false, synthetic, log.into()));
            let mut data = vec![0; log.len() + 5];
            socket.read_exact(&mut data).unwrap();
            assert_eq!(data[0], if synthetic { 2 } else { 0 });
            assert_eq!(&data[1..5], &(log.len() as u32).to_be_bytes());
            assert_eq!(&data[5..], log.as_bytes());
            relay.dismiss(req.id);
            stale = req.id;
            assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        }
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn calibration_requires_separate_approval_and_rechecked_identifiers() {
        let dir = std::env::temp_dir().join(format!("rr-cal-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |header: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(header).unwrap();
            socket
        };
        let log = include_str!("../tests/fixtures/obd-calibration.log");
        let _extra = open(b"K1234extra");
        assert!(relay.poll().is_none());
        let mut old = open(b"F1234");
        let prior = relay.poll().unwrap();
        assert!(prior.freeze && !prior.calibration && prior.ds2.is_empty());
        assert!(!relay.share(prior.id, true, false, false, log.into()));
        relay.dismiss(prior.id);
        assert_eq!(old.read(&mut [0]).unwrap(), 0);
        let mut socket = open(b"K1234");
        let req = relay.poll().unwrap();
        assert!(
            req.calibration
                && !req.obd29
                && !req.fault29
                && !req.cal29
                && !req.freeze
                && !req.telemetry
                && !req.shared
                && !req.timeline
                && !req.survey
                && !req.board
                && !req.vin_search
                && !req.inspection
                && !req.address
                && !req.media
                && req.measurement.is_none()
        );
        assert_eq!(req.code, prior.code);
        assert!(!relay.share(prior.id, true, false, false, log.into()));
        assert!(!relay.share(req.id, false, false, false, log.into()));
        assert!(!relay.share(req.id, true, true, false, log.into()));
        for invalid in [
            include_str!("../tests/fixtures/obd-freeze.log").to_owned(),
            include_str!("../tests/fixtures/obd-telemetry.log").to_owned(),
            include_str!("../tests/fixtures/cal29.log").to_owned(),
            log.replace("calibration", "scan"),
            log.replace("7E9", "7EA"),
            log.replace(
                r#""cleanup_uncertain":false"#,
                r#""cleanup_uncertain":true"#,
            ),
            log.lines()
                .take(log.lines().count() - 1)
                .collect::<Vec<_>>()
                .join("\n"),
            format!("{log}(90) hs0 7E8#04410C0C80\n"),
        ] {
            assert_ne!(invalid, log);
            assert!(!relay.share(req.id, true, false, true, invalid));
        }
        assert!(!relay.poll().unwrap().shared);
        assert!(relay.share(req.id, true, false, true, log.into()));
        assert!(!relay.share(req.id, true, false, true, log.into()));
        let mut data = vec![0; log.len() + 5];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data[0], 2);
        assert_eq!(&data[1..5], &(log.len() as u32).to_be_bytes());
        assert_eq!(&data[5..], log.as_bytes());
        relay.dismiss(req.id);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn freeze_requires_current_confirmation_and_a_complete_response_log() {
        let dir = std::env::temp_dir().join(format!("rrf-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = || {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(b"F1234").unwrap();
            (socket, relay.poll().unwrap())
        };
        let (mut declined, old) = open();
        relay.dismiss(old.id);
        assert_eq!(declined.read(&mut [0]).unwrap(), 0);
        let (mut socket, req) = open();
        assert!(
            req.freeze
                && !req.calibration
                && !req.obd29
                && !req.fault29
                && !req.cal29
                && !req.telemetry
                && !req.shared
                && !req.timeline
                && !req.survey
                && !req.board
                && !req.vin_search
                && !req.inspection
                && !req.media
                && req.measurement.is_none()
        );
        let log = include_str!("../tests/fixtures/obd-freeze.log");
        assert!(!relay.share(old.id, true, false, false, log.into()));
        assert!(!relay.share(req.id, false, false, false, log.into()));
        assert!(!relay.share(req.id, true, true, true, log.into()));
        for invalid in [
            include_str!("../tests/fixtures/inspection.log").to_owned(),
            include_str!("../tests/timeline.csv").to_owned(),
            log.replace("freeze", "scan"),
            log.replace("7E8", "7EA"),
            log.replacen("4202000234", "4202000235", 1),
            log.replace(r#""incomplete":false"#, r#""incomplete":true"#),
            format!("{log}(13) hs0 7E8#04410C0C80\n"),
        ] {
            assert!(!relay.share(req.id, true, false, false, invalid));
        }
        assert!(!relay.poll().unwrap().shared);
        assert!(relay.share(req.id, true, false, true, log.into()));
        assert!(!relay.share(req.id, true, false, true, log.into()));
        let mut data = vec![0; log.len() + 5];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data[0], 2);
        assert_eq!(&data[1..5], &(log.len() as u32).to_be_bytes());
        assert_eq!(&data[5..], log.as_bytes());
        relay.dismiss(req.id);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn address_and_quick_survey_need_distinct_approvals() {
        let dir = std::env::temp_dir().join(format!("rr-address-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |header: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(header).unwrap();
            (socket, relay.poll().unwrap())
        };
        let address = include_str!("../tests/fixtures/address.log");
        let partial = crate::annotate_scan(
            include_str!("../tests/survey.log").into(),
            "Incomplete session · Stopped by operator · 13 received frames".into(),
            "survey".into(),
            2008,
        );
        let (mut quick, old) = open(b"S1234");
        assert!(old.survey && !old.address);
        assert!(!relay.share(old.id, true, false, false, address.into()));
        assert!(!relay.share(old.id, true, true, false, partial.clone()));
        assert!(relay.share(old.id, true, false, true, partial.clone()));
        let mut data = vec![0; partial.len() + 5];
        quick.read_exact(&mut data).unwrap();
        assert_eq!(&data[5..], partial.as_bytes());
        relay.dismiss(old.id);
        let (mut socket, req) = open(b"D1234");
        assert!(
            req.address
                && !req.survey
                && !req.inspection
                && !req.media
                && !req.timeline
                && !req.board
                && !req.vin_search
                && !req.freeze
                && !req.calibration
                && !req.obd29
                && !req.fault29
                && !req.cal29
                && !req.telemetry
                && !req.shared
                && req.measurement.is_none()
        );
        assert_eq!(old.code, req.code);
        assert_ne!(old.id, req.id);
        assert!(!relay.share(old.id, true, false, false, address.into()));
        assert!(!relay.share(req.id, false, false, false, address.into()));
        assert!(!relay.share(req.id, true, true, false, address.into()));
        for invalid in [
            partial,
            address.replace("address", "survey"),
            address.replacen("\"incomplete\":false", "\"incomplete\":true", 1),
            address.replace("hs0", "ms0"),
            include_str!("../tests/fixtures/inspection.log").to_owned(),
        ] {
            assert_ne!(invalid, address);
            assert!(!relay.share(req.id, true, false, true, invalid));
        }
        assert!(!relay.poll().unwrap().shared);
        assert!(relay.share(req.id, true, false, true, address.into()));
        assert!(!relay.share(req.id, true, false, true, address.into()));
        let mut data = vec![0; address.len() + 5];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data[0], 2);
        assert_eq!(&data[1..5], &(address.len() as u32).to_be_bytes());
        assert_eq!(&data[5..], address.as_bytes());
        relay.dismiss(req.id);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn telemetry_requires_new_approval_and_a_complete_monitor_log() {
        let dir = std::env::temp_dir().join(format!("rrp-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = || {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(b"P1234").unwrap();
            (socket, relay.poll().unwrap())
        };
        let (mut declined, old) = open();
        relay.dismiss(old.id);
        assert_eq!(declined.read(&mut [0]).unwrap(), 0);
        let (mut socket, req) = open();
        assert!(
            req.telemetry
                && !req.telemetry29
                && !req.shared
                && !req.freeze
                && !req.calibration
                && !req.obd29
                && !req.fault29
                && !req.cal29
                && !req.timeline
                && !req.survey
                && !req.board
                && !req.vin_search
                && !req.inspection
                && !req.media
                && req.measurement.is_none()
        );
        let log = include_str!("../tests/fixtures/obd-telemetry.log");
        assert!(!relay.share(old.id, true, false, false, log.into()));
        assert!(!relay.share(req.id, false, false, false, log.into()));
        assert!(!relay.share(req.id, true, true, false, log.into()));
        for invalid in [
            include_str!("../tests/fixtures/telemetry29.log").to_owned(),
            include_str!("../tests/fixtures/obd-freeze.log").to_owned(),
            include_str!("../tests/fixtures/measurement.log").to_owned(),
            log.replace("monitor", "scan"),
            log.replacen("7E8", "7E9", 1),
            log.replacen("08100000", "00000000", 1),
            log.lines().take(37).collect::<Vec<_>>().join("\n"),
            format!("{log}(90) hs0 7E8#04410C0C80\n"),
            "x".repeat(TELEMETRY_LIMIT + 1),
        ] {
            assert!(!relay.share(req.id, true, false, true, invalid));
        }
        assert!(!relay.poll().unwrap().shared);
        assert!(relay.share(req.id, true, false, false, log.into()));
        assert!(!relay.share(req.id, true, false, false, log.into()));
        let mut data = vec![0; log.len() + 5];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data[0], 0);
        assert_eq!(&data[1..5], &(log.len() as u32).to_be_bytes());
        assert_eq!(&data[5..], log.as_bytes());
        relay.dismiss(req.id);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn measurement_grants_require_matching_count() {
        let dir = std::env::temp_dir().join(format!("rr-group-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let single = include_str!("../tests/fixtures/measurement.log");
        let two = include_str!("../tests/fixtures/interleaved.log");
        for (msg, accepted, denied) in [
            (&b"M1234\x07\xd8\0\0\0\x01\x07"[..], single, two),
            (
                &b"G1234\x02\x07\xd8\0\0\0\x01\x07\0\0\x01\x08"[..],
                two,
                single,
            ),
        ] {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(msg).unwrap();
            let id = relay.poll().unwrap().id;
            let send = |raw, log: &str| relay.share(id, true, raw, true, log.to_owned());
            assert!(!send(true, accepted));
            assert!(!send(false, denied));
            assert!(!send(
                false,
                include_str!("../tests/fixtures/inspection.log")
            ));
            assert!(!relay.poll().unwrap().shared);
            assert!(send(false, accepted));
            let mut data = vec![0; accepted.len() + 5];
            socket.read_exact(&mut data).unwrap();
            assert_eq!(data[0], 2);
            assert_eq!(&data[5..], accepted.as_bytes());
            relay.dismiss(id);
        }
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn timeline_sends_full_size_without_blocking_revoke() {
        let dir = std::env::temp_dir().join(format!("rr-max-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = || {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(8)))
                .unwrap();
            socket.write_all(b"T1234").unwrap();
            (socket, relay.poll().unwrap().id)
        };
        // Exercise the send buffer at the size of two million maximum-length
        // rows. The helper parser has a separate test with actual CSV rows.
        let bytes = Arc::new(vec![0x5a; 120_000_128]);
        let review = |id| {
            Arc::new(crate::TimelineReview {
                id,
                bytes: bytes.clone(),
                info: crate::TimelineInfo {
                    hs: 2_000_000,
                    ms: 0,
                    marks: 0,
                    elapsed_ms: 180000,
                    clips: 23,
                    status: "elapsed".into(),
                },
            })
        };
        let (mut socket, id) = open();
        assert!(relay.share_timeline(id, true, review(id)));
        let mut header = [0; 5];
        socket.read_exact(&mut header).unwrap();
        assert_eq!(header[1..], (bytes.len() as u32).to_be_bytes());
        let mut buf = vec![0; 65536];
        for chunk in bytes.chunks(65536) {
            socket.read_exact(&mut buf[..chunk.len()]).unwrap();
            assert!(chunk == &buf[..chunk.len()]);
        }
        relay.dismiss(id);
        let (mut slow, id) = open();
        assert!(relay.share_timeline(id, true, review(id)));
        slow.read_exact(&mut header).unwrap();
        assert!(relay.poll().unwrap().shared);
        relay.dismiss(id);
        let mut received = 0;
        loop {
            match slow.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => received += n,
                Err(e) if e.kind() == ErrorKind::ConnectionReset => break,
                other => panic!("unexpected read after revoke: {other:?}"),
            }
        }
        assert!(received < bytes.len());
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn timeline_only_shares_the_fresh_confirmed_review() {
        let dir = std::env::temp_dir().join(format!("rrt-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |kind| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(&[kind, 1, 2, 3, 4]).unwrap();
            if kind == BOARD_REQUEST {
                socket.write_all(&[7; 18]).unwrap();
            }
            (socket, relay.poll().unwrap())
        };
        let log = include_str!("../tests/timeline.csv");
        let review = |id| {
            Arc::new(crate::TimelineReview {
                id,
                bytes: Arc::new(log.as_bytes().to_vec()),
                info: crate::TimelineInfo {
                    hs: 4,
                    ms: 4,
                    marks: 1,
                    elapsed_ms: 2000,
                    clips: 1,
                    status: "stopped".into(),
                },
            })
        };
        for kind in b"CSVIDAFKEJLP".iter().copied().chain([BOARD_REQUEST]) {
            let (_socket, req) = open(kind);
            assert_eq!(req.board, kind == BOARD_REQUEST);
            assert!(!req.timeline && !relay.share_timeline(req.id, true, review(req.id)));
            relay.dismiss(req.id);
        }
        let (mut socket, old) = open(b'T');
        assert!(
            old.timeline
                && !old.board
                && !old.survey
                && !old.media
                && !old.inspection
                && !old.vin_search
        );
        let stale = review(old.id);
        relay.dismiss(old.id);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        let (mut socket, req) = open(b'T');
        assert_ne!(req.id, old.id);
        assert_eq!(req.code, old.code);
        assert!(!relay.share_timeline(req.id, true, stale));
        assert!(!relay.share_timeline(req.id, false, review(req.id)));
        for raw in [false, true] {
            assert!(!relay.share(req.id, true, raw, false, log.into()));
        }
        assert!(!relay.poll().unwrap().shared);
        assert!(relay.share_timeline(req.id, true, review(req.id)));
        assert!(!relay.share_timeline(req.id, true, review(req.id)));
        let mut data = vec![0; log.len() + 5];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data[0], 1);
        assert_eq!(data[1..5], (log.len() as u32).to_be_bytes());
        assert_eq!(&data[5..], log.as_bytes());
        relay.stop();
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn listen_29_is_one_use_and_cannot_share_a_capture_or_board_result() {
        let dir = std::env::temp_dir().join(format!("rrl-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |kind| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(&[kind, 1, 2, 3, 4]).unwrap();
            assert!(relay.poll().is_none());
            socket.write_all(&[7; 18]).unwrap();
            (socket, relay.poll().unwrap())
        };
        for kind in [BOARD_REQUEST, ADAPTER_REQUEST] {
            let (_socket, req) = open(kind);
            assert!(!req.listen29 && relay.claim_listen(req.id, true).is_none());
            assert!(!relay.deliver(req.id, Delivery::Reception([0; 4])));
            relay.dismiss(req.id);
        }
        let (mut socket, req) = open(LISTEN_REQUEST);
        assert!(req.listen29 && req.board && !req.adapter_check && !req.shared);
        assert!(relay.review_board(req.id, true).is_none());
        assert!(!relay.deliver(req.id, Delivery::Board(vec![7; BOARD_BYTES], false)));
        assert!(!relay.share(req.id, true, true, false, "example".into()));
        assert!(!relay.deliver(req.id, Delivery::Reception([0; 4])));
        assert!(!relay.listen_29(req.id, false).error.is_empty());
        assert!(relay.claim_listen(req.id - 1, true).is_none());
        assert_eq!(relay.claim_listen(req.id, true), Some([7; 18]));
        assert!(relay.claim_listen(req.id, true).is_none());
        assert!(!relay.deliver(req.id, Delivery::Reception([2, 3, 0, 0])));
        assert!(relay.deliver(req.id, Delivery::Reception([320, 3, 0, 0])));
        assert!(!relay.deliver(req.id, Delivery::Reception([0; 4])));
        let mut reply = [0; 5 + LISTEN_BYTES];
        socket.read_exact(&mut reply).unwrap();
        assert_eq!(reply, [LISTEN_REPLY, 0, 0, 0, 8, 1, 64, 0, 3, 0, 0, 0, 0]);
        relay.dismiss(req.id);
        let (_socket, next) = open(LISTEN_REQUEST);
        assert!(!relay.deliver(req.id, Delivery::Reception([0; 4])));
        // Wrong revision must fail before any hardware access, without
        // returning a misleading 'zero frames' result to the client.
        let result = relay.listen_29(next.id, true);
        assert!(!result.shared && result.log.is_empty() && !result.error.is_empty());
        assert!(relay.poll().is_none());
        let (socket, next) = open(LISTEN_REQUEST);
        drop(socket);
        assert!(relay.claim_listen(next.id, true).is_none());
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn board_result_requires_one_current_confirmed_board_request() {
        let dir = std::env::temp_dir().join(format!("rrb-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        assert_eq!(relay.start(dir.display().to_string()), "");
        let open = |header: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(header).unwrap();
            socket
        };
        let payload = [0, 1, 0, 0, 5, 1, 1, 1, 16, 0, 1, 1, 8, 0];
        let send = |id, confirmed| {
            let mut report = crate::BoardReport::decode(&payload).unwrap();
            report.request_id = id;
            relay.share_board(id, confirmed, std::sync::Arc::new(report))
        };
        let mut setup = [0; BOARD_HEADER];
        setup[0] = ADAPTER_REQUEST;
        setup[5] = 1;
        let mut socket = open(&setup);
        let request = relay.poll().unwrap();
        assert!(request.adapter_check && request.board && !request.shared);
        assert!(relay.review_board(request.id, false).is_none());
        assert!(!send(request.id, true));
        assert!(!relay.share(request.id, true, false, false, "example".into()));
        let mut result = payload;
        result[0] = 1;
        let mut report = crate::BoardReport::decode_for(&result, true).unwrap();
        report.request_id = request.id;
        let report = Arc::new(report);
        assert!(!relay.share_board(request.id, false, report.clone()));
        assert!(relay.share_board(request.id, true, report.clone()));
        assert!(!relay.share_board(request.id, true, report));
        let mut reply = [0; 5 + BOARD_BYTES];
        socket.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0], ADAPTER_REPLY);
        assert_eq!(&reply[5..], &result);
        relay.dismiss(request.id);
        drop(socket);
        for header in [
            &b"C1234"[..],
            b"S1234",
            b"V1234",
            b"O1234",
            b"I1234",
            b"D1234",
            b"A1234",
            b"F1234",
            b"T1234",
            b"M1234\x07\xd8\0\0\0\x01\x07",
            b"G1234\x02\x07\xd8\0\0\0\x01\x07\0\0\x01\x08",
        ] {
            let mut socket = open(header);
            let other = relay.poll().unwrap();
            assert!(!other.board && !send(other.id, true));
            relay.dismiss(other.id);
            assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        }
        let mut scan = open(b"I1234");
        let req = relay.poll().unwrap();
        assert!(req.inspection && !req.survey && !req.vin_search && !req.board);
        let detailed = include_str!("../tests/fixtures/inspection.log");
        assert!(!relay.share(req.id, false, false, false, detailed.into()));
        assert!(!relay.share(req.id, true, true, false, detailed.into()));
        for invalid in [
            detailed.replace("inspection", "survey"),
            detailed.replace("ms0", "can0"),
            format!("{detailed}(9.0) hs0 7E8#0100\n"),
            detailed.lines().next().unwrap().into(),
        ] {
            assert!(!relay.share(req.id, true, false, false, invalid));
        }
        assert!(relay.share(req.id, true, false, false, detailed.into()));
        assert!(!relay.share(req.id, true, false, false, detailed.into()));
        let mut result = vec![0; detailed.len() + 5];
        scan.read_exact(&mut result).unwrap();
        assert_eq!(result[0], 0);
        assert_eq!(&result[5..], detailed.as_bytes());
        relay.dismiss(req.id);
        let mut audio = open(b"A1234");
        let req = relay.poll().unwrap();
        assert!(req.media && !req.inspection && !req.survey && !req.vin_search && !req.board);
        let media = include_str!("../tests/fixtures/media.log");
        assert!(!relay.share(req.id, false, false, false, media.into()));
        assert!(!relay.share(req.id, true, true, false, media.into()));
        for invalid in [
            detailed.into(),
            media.replace("media", "survey"),
            media.replace("ms0", "hs0"),
            media.replace("72F", "7AC"),
            media.replace("ms0 778", "ms0 70D"),
            format!("{media}(9.0) ms0 72F#035902AF\n"),
            media.lines().next().unwrap().into(),
        ] {
            assert!(!relay.share(req.id, true, false, false, invalid));
        }
        assert!(relay.share(req.id, true, false, false, media.into()));
        assert!(!relay.share(req.id, true, false, false, media.into()));
        let mut result = vec![0; media.len() + 5];
        audio.read_exact(&mut result).unwrap();
        assert_eq!(&result[5..], media.as_bytes());
        relay.dismiss(req.id);
        let mut vin = open(b"V1234");
        let req = relay.poll().unwrap();
        assert!(req.vin_search && !req.vin29 && !req.survey && !req.board);
        let log = include_str!("../tests/fixtures/identify.log");
        for (confirm, raw, data) in [
            (false, false, log.to_owned()),
            (true, true, log.to_owned()),
            (
                true,
                false,
                include_str!("../tests/fixtures/vin29.log").to_owned(),
            ),
            (true, false, log.replace("identify", "survey")),
            (
                true,
                false,
                log.replace("incomplete\":false", "incomplete\":true"),
            ),
            (true, false, format!("{log}(3.0) hs0 18DAF110#035902FF\n")),
            (true, false, "x".repeat(65537)),
        ] {
            assert!(!relay.share(req.id, confirm, raw, false, data));
        }
        assert!(relay.share(req.id, true, false, false, log.into()));
        assert!(!relay.share(req.id, true, false, false, log.into()));
        let mut result = vec![0; log.len() + 5];
        vin.read_exact(&mut result).unwrap();
        assert_eq!(result[0], 0);
        assert_eq!(&result[5..], log.as_bytes());
        relay.dismiss(req.id);
        let _old = open(b"B1234");
        assert!(relay.poll().is_none());
        let _old_watch = open(b"W1234");
        assert!(relay.poll().is_none());
        let header = [b"U1234".as_slice(), &[1, 0], &[3; 16]].concat();
        let _extra = open(&[header.as_slice(), &[5]].concat());
        assert!(relay.poll().is_none());
        let mut declined = open(&header);
        let previous = relay.poll().unwrap();
        relay.dismiss(previous.id);
        assert_eq!(declined.read(&mut [0]).unwrap(), 0);
        let mut socket = open(b"U12");
        assert!(relay.poll().is_none());
        socket.write_all(&header[3..BOARD_HEADER - 1]).unwrap();
        assert!(relay.poll().is_none());
        socket.write_all(&header[BOARD_HEADER - 1..]).unwrap();
        let current = relay.poll().unwrap();
        assert!(current.board && !current.survey && current.measurement.is_none());
        assert_eq!(current.code, previous.code);
        assert!(relay.board_binding(previous.id).is_none());
        assert!(relay.review_board(previous.id, false).is_none());
        assert_eq!(relay.board_binding(current.id).unwrap().0, header[5..]);
        let mut stale = crate::BoardReport::decode(&payload).unwrap();
        stale.request_id = previous.id;
        assert!(!relay.share_board(current.id, true, Arc::new(stale)));
        let mut wrong = payload;
        wrong[2] ^= 1;
        let mut wrong = crate::BoardReport::decode(&wrong).unwrap();
        wrong.request_id = current.id;
        assert!(!relay.share_board(current.id, true, Arc::new(wrong)));
        assert!(!send(previous.id, true));
        assert!(!send(current.id, false));
        for (raw, synthetic) in [(false, false), (true, false), (false, true), (true, true)] {
            assert!(!relay.share(current.id, true, raw, synthetic, "0123456789".into()));
        }
        assert!(!relay.poll().unwrap().shared);
        assert!(send(current.id, true));
        assert!(relay.poll().unwrap().shared);
        assert!(relay.board_binding(current.id).is_none());
        assert!(!send(current.id, true));
        let mut data = [0; 19];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data[..5], [4, 0, 0, 0, 14]);
        assert_eq!(data[5..], payload);
        relay.dismiss(current.id);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        let mut expired = open(&header);
        let id = relay.poll().unwrap().id;
        relay
            .0
            .lock()
            .unwrap()
            .0
            .as_mut()
            .unwrap()
            .peer
            .as_mut()
            .unwrap()
            .deadline = Instant::now();
        assert!(!send(id, true));
        assert_eq!(expired.read(&mut [0]).unwrap(), 0);
        relay.stop();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn grouped_measurement_requires_complete_ordered_distinct_keys() {
        let pair = || {
            let (sender, socket) = UnixStream::pair().unwrap();
            socket.set_nonblocking(true).unwrap();
            let peer = Peer {
                socket,
                header: [0; MAX_HEADER],
                used: 0,
                deadline: Instant::now() + Duration::from_secs(3),
                request: None,
                listening: false,
            };
            (sender, peer)
        };
        let group = |keys: &[u32]| {
            let mut msg = b"G1234".to_vec();
            msg.push(keys.len() as u8);
            msg.extend([7, 216, 0]); // 2008 TDV8
            for key in keys {
                msg.extend(key.to_be_bytes());
            }
            msg
        };
        let keys = [263, 6836, 18, 5, 0, 46];
        for count in 2..=6 {
            let (mut socket, mut peer) = pair();
            for byte in group(&keys[..count]) {
                assert!(peer.request.is_none());
                socket.write_all(&[byte]).unwrap();
                assert!(peer.update(91));
            }
            let req = peer.request.as_ref().unwrap();
            assert_eq!((req.id, req.code.as_str()), (91, "31323334"));
            let m = req.measurement.as_ref().unwrap();
            assert_eq!((m.year, m.engine.as_str(), m.key), (2008, "3.6 TDV8", 263));
            assert_eq!(m.additional_keys, &keys[1..count]);
            assert!(!req.survey && !req.board && !req.timeline && !req.shared);
            socket.write_all(&[0]).unwrap();
            assert!(!peer.update(91));
        }

        let mut bad_profile = group(&keys[..2]);
        bad_profile[8] = 3;
        let mut trailing = group(&keys[..3]);
        trailing[5] = 2;
        for bad in [
            group(&[]),
            group(&[0]),
            group(&[0, 1, 2, 3, 4, 5, 6]),
            group(&[263, 263]),
            group(&[1, 263, 263]),
            group(&[6837, 42]),
            group(&[1, 6837]),
            bad_profile,
            trailing,
        ] {
            let (mut socket, mut peer) = pair();
            socket.write_all(&bad).unwrap();
            assert!(!peer.update(1), "{bad:?}");
        }
        let (mut socket, mut peer) = pair();
        let cut = group(&keys);
        socket.write_all(&cut[..cut.len() - 1]).unwrap();
        socket.shutdown(Shutdown::Write).unwrap();
        assert!(!peer.update(1));
        assert!(peer.request.is_none());
    }

    #[test]
    fn only_a_current_confirmed_socket_receives_one_message() {
        let dir = std::env::temp_dir().join(format!("rr-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let relay = AppRelay::new();
        let start = || relay.start(dir.display().to_string());
        assert_eq!(start(), "");
        assert_ne!(AppRelay::new().start(dir.display().to_string()), "");
        let open = |header: &[u8]| {
            let mut socket = UnixStream::connect(endpoint(&dir, false).unwrap()).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.write_all(header).unwrap();
            socket
        };
        let _invalid = open(b"?1234");
        assert!(relay.poll().is_none());
        let mut c = open(b"C123");
        assert!(relay.poll().is_none());
        c.write_all(b"4").unwrap();
        let first = relay.poll().unwrap();
        assert!(!first.survey);
        let send = |id, confirmed| relay.share(id, confirmed, true, true, "data".into());
        assert!(!send(first.id, false));
        relay.dismiss(first.id);
        assert_eq!(c.read(&mut [0]).unwrap(), 0);
        let mut s = open(b"C1234");
        let second = relay.poll().unwrap();
        assert!(!second.survey && second.code == first.code && second.id != first.id);
        assert!(!send(first.id, true));
        assert!(send(second.id, true));
        assert!(!send(second.id, true));
        let mut data = [0; 9];
        s.read_exact(&mut data).unwrap();
        assert_eq!(&data, b"\x03\0\0\0\x04data");
        relay.stop();
        assert_eq!(s.read(&mut [0]).unwrap(), 0);
        assert_eq!(start(), "");
        let _extra = open(b"C12345");
        assert!(relay.poll().is_none());
        let mut partial = open(b"M1234\x07\xd8");
        assert!(relay.poll().is_none());
        partial.write_all(&[0, 0, 0, 1, 7]).unwrap();
        let request = relay.poll().unwrap();
        let m = request.measurement.unwrap();
        assert_eq!((m.year, m.engine.as_str(), m.key), (2008, "3.6 TDV8", 263));
        assert!(m.additional_keys.is_empty());
        assert_eq!(request.code, "31323334");
        assert!(!request.survey && !request.shared);
        partial.write_all(&[1]).unwrap();
        assert!(relay.poll().is_none());
        for body in [
            [7, 216, 3, 0, 0, 1, 7],
            [7, 216, 255, 0, 0, 1, 7],
            [7, 216, 0, 0, 0, 255, 255],
            [7, 208, 0, 0, 0, 1, 7],
        ] {
            let _bad = open(&[&b"M1234"[..], &body[..]].concat());
            assert!(relay.poll().is_none());
        }
        let _expired = open(b"S1234");
        assert!(relay.poll().is_some());
        relay
            .0
            .lock()
            .unwrap()
            .0
            .as_mut()
            .unwrap()
            .peer
            .as_mut()
            .unwrap()
            .deadline = Instant::now();
        assert!(relay.poll().is_none());
        relay.stop();
        fs::remove_dir_all(dir.join(".rr-diagnostics")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join(".rr-diagnostics")).unwrap();
        assert_ne!(start(), "");
        fs::remove_dir_all(dir).unwrap();
    }
}
