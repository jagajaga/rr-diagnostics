use super::*;
use crate::wire::measurement::grant::{MAX_LOG, MonitorPlan};
use crate::{Analysis, inspect_log};
use serde_json::{Value, json};

#[derive(Default)]
pub struct AppClient(Mutex<Option<Pending>>);

/// A validated 29-bit Mode 01 log can represent only one kind of read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode01Evidence {
    Snapshot,
    Recording,
}
impl Mode01Evidence {
    pub fn from_log(log: &str) -> Option<Self> {
        if log.len() > OBD29_LIMIT {
            return None;
        }
        if crate::emissions_log(log.to_owned()) {
            Some(Self::Snapshot)
        } else if crate::telemetry29_log(log.to_owned()) {
            Some(Self::Recording)
        } else {
            None
        }
    }
}

pub struct SessionView {
    pub capture: Option<Arc<Analysis>>,
    pub raw: bool,
    pub mode01: Option<Mode01Evidence>,
    pub fault29: Option<Value>,
    pub status: Value,
}
struct Pending {
    socket: UnixStream,
    code: String,
    action: String,
    outcome: Arc<Mutex<Outcome>>,
    expires: Instant,
}
enum Outcome {
    Waiting,
    Ready(Payload, Instant),
    Closed,
}
enum Payload {
    Capture(Arc<Analysis>, u8, Option<Mode01Evidence>, Option<Value>),
    Board(crate::BoardReport),
    Reception([u16; 4]),
}
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
fn receive(
    mut socket: UnixStream,
    kind: u8,
    expires: Instant,
    expected_plan: Option<MonitorPlan>,
) -> io::Result<Outcome> {
    socket.set_read_timeout(Some(REQUEST))?;
    let mut header = [0; 5];
    socket.read_exact(&mut header)?;
    let size = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
    let setup = kind == ADAPTER_REQUEST;
    let board = kind == BOARD_REQUEST || setup;
    let ds2 = ds2_action(kind);
    let valid = if kind == LISTEN_REQUEST {
        header[0] == LISTEN_REPLY && size == LISTEN_BYTES
    } else if board {
        header[0] == (if setup { ADAPTER_REPLY } else { BOARD_REPLY }) && size == BOARD_BYTES
    } else if module_action(kind).is_some() {
        header[0] == 0 && (1..=crate::capture::module_read::LIMIT).contains(&size)
    } else if ds2.is_some() {
        header[0] == 0 && (1..=DS2_LIMIT).contains(&size)
    } else if kind == b'T' {
        header[0] == 1 && (1..=TIMELINE_LIMIT).contains(&size)
    } else if matches!(kind, b'F' | b'Z') {
        matches!(header[0], 0 | 2) && (1..=FREEZE_LIMIT).contains(&size)
    } else if kind == b'K' {
        matches!(header[0], 0 | 2) && (1..=CALIBRATION_LIMIT).contains(&size)
    } else if kind == b'L' {
        matches!(header[0], 0 | 2) && (1..=CAL29_LIMIT).contains(&size)
    } else if kind == b'J' {
        matches!(header[0], 0 | 2) && (1..=FAULT29_LIMIT).contains(&size)
    } else if matches!(kind, b'E' | b'X' | READINESS29) {
        matches!(header[0], 0 | 2) && (1..=OBD29_LIMIT).contains(&size)
    } else if kind == b'P' {
        matches!(header[0], 0 | 2) && (1..=TELEMETRY_LIMIT).contains(&size)
    } else if matches!(kind, b'M' | b'G') {
        expected_plan.is_some() && matches!(header[0], 0 | 2) && (1..=MAX_LOG).contains(&size)
    } else if matches!(kind, b'S' | b'I' | b'D' | b'A') {
        matches!(header[0], 0 | 2) && (1..=LIMIT).contains(&size)
    } else if kind == b'O' {
        matches!(header[0], 0 | 2) && (1..=VIN29_LIMIT).contains(&size)
    } else if kind == b'V' {
        matches!(header[0], 0 | 2) && (1..=65536).contains(&size)
    } else {
        header[0] < BOARD_REPLY && (1..=LIMIT).contains(&size)
    };
    if !valid || Instant::now() >= expires {
        return Err(io::Error::other("Unexpected or expired response"));
    }
    let mut bytes = vec![0; size];
    let deadline =
        expires.min(Instant::now() + Duration::from_secs(if kind == b'T' { 21 } else { 6 }));
    let mut tail = &mut bytes[..];
    while !tail.is_empty() {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(ErrorKind::TimedOut)?;
        socket.set_read_timeout(Some(remaining))?;
        let n = socket.read(tail)?;
        if n == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        tail = &mut tail[n..];
    }
    if Instant::now() >= expires {
        return Err(io::Error::other("Expired response"));
    }
    socket.set_nonblocking(true)?;
    let payload = if kind == LISTEN_REQUEST {
        let counts = std::array::from_fn(|i| u16::from_be_bytes([bytes[2 * i], bytes[2 * i + 1]]));
        if !valid_reception(counts) {
            return Err(io::Error::other("Invalid CAN reception counts"));
        }
        Payload::Reception(counts)
    } else if board {
        Payload::Board(
            crate::BoardReport::decode_for(&bytes, setup)
                .ok_or_else(|| io::Error::other("Invalid board report"))?,
        )
    } else {
        let log = String::from_utf8(bytes).map_err(|_| io::Error::other("Invalid encoding"))?;
        if let Some(action) = ds2
            && !crate::ds2_recording(&log, action)
        {
            return Err(io::Error::other(
                "Expected a complete DS2 recording for this request",
            ));
        }
        let lines = expected_plan.as_ref().map(|_| log.lines().count());
        if kind == b'Z' && !crate::freeze29_log(log.clone()) {
            return Err(io::Error::other(
                "Expected complete 29-bit OBD freeze frame scan",
            ));
        }
        if kind == b'F' && !crate::capture::freeze_log(&log) {
            return Err(io::Error::other("Expected complete OBD freeze frame scan"));
        }
        if kind == b'K' && !crate::capture::calibration_log(&log) {
            return Err(io::Error::other("Expected a complete OBD calibration read"));
        }
        if kind == READINESS29 && !crate::readiness29_log(log.clone()) {
            return Err(io::Error::other("Expected complete 29-bit readiness read"));
        }
        if kind == b'O' && !crate::vin29_log(log.clone()) {
            return Err(io::Error::other("Expected complete 29-bit OBD VIN read"));
        }
        if kind == b'L' && !crate::cal29_log(log.clone()) {
            return Err(io::Error::other(
                "Expected complete 29-bit emissions calibration read",
            ));
        }
        let fault29 = if matches!(kind, b'J' | b'C') && header[0] & 1 == 0 && size <= FAULT29_LIMIT
        {
            crate::fault29_report(&log)
        } else {
            None
        };
        if kind == b'J' && fault29.is_none() {
            return Err(io::Error::other(
                "Expected complete 29-bit emissions fault read",
            ));
        }
        let mode01 = if matches!(kind, b'E' | b'X' | b'C') && header[0] & 1 == 0 {
            Mode01Evidence::from_log(&log)
        } else {
            None
        };
        if (kind == b'E' && mode01 != Some(Mode01Evidence::Snapshot))
            || (kind == b'X' && mode01 != Some(Mode01Evidence::Recording))
        {
            return Err(io::Error::other(
                "Expected complete 29-bit Mode 01 responses for this request",
            ));
        }
        if kind == b'A' && !crate::capture::media_log(&log) {
            return Err(io::Error::other("Expected media scan log"));
        }
        if kind == b'S' && !crate::capture::survey_log(&log) {
            return Err(io::Error::other("Expected quick survey log"));
        }
        if kind == b'I' && !crate::capture::inspection_log(&log) {
            return Err(io::Error::other("Expected detailed scan log"));
        }
        let data = if let Some(action) = module_action(kind) {
            crate::capture::module_read::checked(action, log)
                .ok_or_else(|| io::Error::other("Expected complete single-module read"))?
        } else if kind == b'T' {
            crate::capture::timeline::recording(&log)
                .ok_or_else(|| io::Error::other("Expected a complete raw timeline"))?
        } else {
            inspect_log(log, header[0] & 1 != 0)
        };
        if let Some(plan) = expected_plan
            && !plan.matches(lines.unwrap_or_default(), &data)
        {
            return Err(io::Error::other("Unexpected measurement result"));
        }
        if kind == READINESS29 && data.readiness.is_empty() {
            return Err(io::Error::other("Missing 29-bit readiness results"));
        }
        if kind == b'L' && data.calibrations.is_empty() {
            return Err(io::Error::other("Missing 29-bit calibration inventory"));
        }
        if kind == b'D' && data.address_results.is_empty() {
            return Err(io::Error::other("Expected complete address scan"));
        }
        if kind == b'P' && data.telemetry_sources.is_empty() {
            return Err(io::Error::other(
                "Expected complete OBD telemetry recording",
            ));
        }
        // A UDS identification and a functional OBD read may return the same
        // VIN. Only the exact operation approved on the Mac can satisfy a grant.
        if matches!(kind, b'V' | b'O') {
            let expected = if kind == b'V' { "identify" } else { "vin29" };
            if !data
                .scan_outcome
                .as_ref()
                .is_some_and(|s| s.operation == expected)
                || data
                    .vin_search
                    .as_ref()
                    .and_then(|v| v.profile.as_ref())
                    .is_none()
            {
                return Err(io::Error::other("Expected a matching VIN search log"));
            }
        }
        Payload::Capture(Arc::new(data), header[0], mode01, fault29)
    };
    if Instant::now() >= expires {
        return Err(ErrorKind::TimedOut.into());
    }
    Ok(Outcome::Ready(payload, Instant::now() + GRANT))
}
impl Pending {
    fn start(
        action: String,
        kind: u8,
        selection: Option<(RelayMeasurement, MonitorPlan)>,
        board: Option<crate::mongoose::BoardMatch>,
    ) -> io::Result<Self> {
        let home = std::env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?;
        let mut header = [kind; 5];
        File::open("/dev/urandom")?.read_exact(&mut header[1..])?;
        let code = format!(
            "{:08X}",
            u32::from_be_bytes(header[1..].try_into().unwrap())
        );
        let mut message = header.to_vec();
        if let Some(binding) = board {
            message.extend(binding);
        }
        let (measurement, expected_plan) = selection.unzip();
        if let Some(m) = measurement {
            let code = ENGINES
                .iter()
                .position(|v| *v == m.engine)
                .ok_or(ErrorKind::InvalidInput)?;
            if !m.additional_keys.is_empty() {
                message.push((1 + m.additional_keys.len()) as u8);
            }
            message.extend(m.year.to_be_bytes());
            message.push(code as u8);
            message.extend(m.key.to_be_bytes());
            for key in m.additional_keys {
                message.extend(key.to_be_bytes());
            }
        }
        let mut socket = UnixStream::connect(endpoint(Path::new(&home), false)?)?;
        socket.write_all(&message)?;
        let reader = socket.try_clone()?;
        let outcome = Arc::new(Mutex::new(Outcome::Waiting));
        let result = outcome.clone();
        let expires = Instant::now() + REQUEST;
        std::thread::Builder::new().spawn(move || {
            let value = receive(reader, kind, expires, expected_plan).unwrap_or(Outcome::Closed);
            let value = match &value {
                Outcome::Ready(Payload::Board(report), _)
                    if !board.is_some_and(|b| b[..2] == report.payload()[1..3]) =>
                {
                    Outcome::Closed
                }
                _ => value,
            };
            *result.lock().unwrap() = value;
        })?;
        Ok(Self {
            socket,
            code,
            action,
            outcome,
            expires,
        })
    }
    fn view(&mut self) -> SessionView {
        let mut outcome = self.outcome.lock().unwrap();
        let mut view = SessionView {
            capture: None,
            raw: false,
            mode01: None,
            fault29: None,
            status: json!({"state":"closed","action":self.action,"code":self.code}),
        };
        match &*outcome {
            Outcome::Waiting if Instant::now() < self.expires => {
                view.status["state"] = json!("waiting")
            }
            // The reader sets O_NONBLOCK on the shared descriptor before publishing.
            Outcome::Ready(payload, deadline)
                if Instant::now() < *deadline
                    && matches!(self.socket.read(&mut [0]),Err(e) if e.kind()==ErrorKind::WouldBlock) =>
            {
                view.status["state"] = json!("ready");
                match payload {
                    Payload::Board(report) => view.status["board"] = report.json(),
                    Payload::Reception([hs, hs_ids, ms, ms_ids]) => {
                        view.status["reception"] = json!({
                            "hs":{"frames":hs,"distinct_ids":hs_ids},
                            "ms":{"frames":ms,"distinct_ids":ms_ids},
                            "id_bits":29, "seconds_per_bus":2,
                            "electrical_silence_verified":false,
                            "ecu_diagnosis":false
                        });
                    }
                    Payload::Capture(data, flags, mode01, fault29) => {
                        view.mode01 = *mode01;
                        view.fault29 = fault29.clone();
                        view.capture = Some(data.clone());
                        view.raw = flags & 1 != 0;
                        view.status["synthetic"] = json!(flags & 2 != 0);
                    }
                }
            }
            _ => {
                let _ = self.socket.shutdown(Shutdown::Both);
                *outcome = Outcome::Closed;
            }
        }
        view
    }
}
// This only tests the path to the running app. A local version reply
// cannot authenticate a process or provide any hardware evidence.
fn check_reply(mut stream: UnixStream) -> io::Result<String> {
    let end = Instant::now() + Duration::from_secs(3);
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    stream.write_all(CHECK)?;
    let mut reply = [0; 40];
    let mut count = 0;
    loop {
        if count == reply.len() || Instant::now() >= end {
            return Err(ErrorKind::InvalidData.into());
        }
        // On Darwin, resetting SO_RCVTIMEO after the peer closed can
        // return EINVAL even with a complete reply waiting in the buffer.
        use std::os::fd::AsRawFd;
        let mut fd = libc::pollfd {
            fd: stream.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = end.saturating_duration_since(Instant::now()).as_millis() as i32;
        // SAFETY: fd is one writable pollfd and the stream owns it for this call.
        match unsafe { libc::poll(&mut fd, 1, ms) } {
            -1 => return Err(io::Error::last_os_error()),
            0 => return Err(ErrorKind::TimedOut.into()),
            _ => {}
        }
        let n = stream.read(&mut reply[count..])?;
        if n == 0 {
            break;
        }
        count += n;
    }
    let version = std::str::from_utf8(&reply[..count])
        .ok()
        .and_then(|s| s.strip_prefix("!RR01"))
        .filter(|s| {
            let mut fields = s.split('.');
            (0..3).all(|_| {
                fields
                    .next()
                    .is_some_and(|p| p.parse::<u32>().is_ok_and(|n| n.to_string() == p))
            }) && fields.next().is_none()
        })
        .ok_or(ErrorKind::InvalidData)?;
    Ok(version.to_owned())
}

// Both the relay dispatcher and MCP coverage use this fixed list.
const BENCH_REQUESTS: &[(u8, &str)] = &[
    (b'V', "identify"),
    (b'O', "vin29"),
    (b'S', "survey"),
    (b'I', "inspection"),
    (b'D', "address"),
    (b'A', "media"),
    (b'F', "freeze"),
    (b'Z', "freeze29"),
    (b'K', "calibration"),
    (b'E', "obd29"),
    (READINESS29, "readiness29"),
    (b'J', "fault29"),
    (b'L', "cal29"),
    (b'P', "telemetry"),
    (b'X', "telemetry29"),
    (b'T', "timeline"),
];

fn bench_actions() -> impl Iterator<Item = &'static (u8, &'static str)> {
    BENCH_REQUESTS
        .iter()
        .chain(DS2_ACTIONS.iter())
        .chain(MODULE_ACTIONS.iter())
}

impl AppClient {
    pub fn bench_requests() -> Vec<&'static str> {
        bench_actions().map(|(_, action)| *action).collect()
    }

    pub fn check_connection(&self) -> (&'static str, Option<String>) {
        // Keep the one-request relay available to an existing review.
        let Ok(mut current) = self.0.try_lock() else {
            return ("busy", None);
        };
        // An app relaunch closes the old socket. Preserve the final status
        // for its caller while allowing a fresh readiness check, just as
        // submit() permits a new request once the old grant is closed.
        if let Some(request) = current.as_mut()
            && request.view().status["state"] != "closed"
        {
            return ("busy", None);
        }
        drop(current); // Never hold the session lock while waiting for the UI.
        let Some(socket) = std::env::var_os("HOME")
            .and_then(|home| endpoint(Path::new(&home), false).ok())
            .and_then(|path| UnixStream::connect(path).ok())
        else {
            return ("unavailable", None);
        };
        match check_reply(socket) {
            Ok(version) if version == env!("RR_BUILD_VERSION") => ("ready", Some(version)),
            Ok(version) => ("version_mismatch", Some(version)),
            Err(_) => ("unconfirmed", None),
        }
    }

    pub fn snapshot(&self) -> SessionView {
        self.0
            .lock()
            .unwrap()
            .as_mut()
            .map(Pending::view)
            .unwrap_or(SessionView {
                capture: None,
                raw: false,
                mode01: None,
                fault29: None,
                status: json!({"state":"idle"}),
            })
    }
    pub fn request(&self, action: String) -> Result<String, String> {
        self.submit(action, None, None)
    }
    pub fn request_adapter_check(
        &self,
        binding: crate::mongoose::BoardMatch,
    ) -> Result<String, String> {
        self.submit("adapter_check".into(), None, Some(binding))
    }
    pub fn request_listen_29(
        &self,
        binding: crate::mongoose::BoardMatch,
    ) -> Result<String, String> {
        self.submit("listen_29".into(), None, Some(binding))
    }
    pub fn request_board(&self, binding: crate::mongoose::BoardMatch) -> Result<String, String> {
        self.submit("board".into(), None, Some(binding))
    }
    pub fn request_measurement(
        &self,
        m: RelayMeasurement,
        db: &crate::Sdd,
    ) -> Result<String, String> {
        if !m.valid() {
            return Err("Invalid measurement request".into());
        }
        let keys: Vec<_> = std::iter::once(m.key)
            .chain(m.additional_keys.iter().copied())
            .collect();
        // The helper keeps its own verified order to check the returned log.
        // Single-key logs use the original format with no plan in the header.
        let plan = db.monitor_plan(m.year, &m.engine, &keys)?;
        self.submit("measurement".into(), Some((m, plan)), None)
    }
    fn submit(
        &self,
        action: String,
        selection: Option<(RelayMeasurement, MonitorPlan)>,
        board: Option<crate::mongoose::BoardMatch>,
    ) -> Result<String, String> {
        let mut current = self.0.lock().unwrap();
        let kind = match action.as_str() {
            "measurement" => {
                let Some((m, _)) = selection.as_ref() else {
                    return Err("Invalid measurement request".into());
                };
                if m.additional_keys.is_empty() {
                    b'M'
                } else {
                    b'G'
                }
            }
            "current" => b'C',
            "adapter_check" if board.is_some() => ADAPTER_REQUEST,
            "board" if board.is_some() => BOARD_REQUEST,
            "listen_29" if board.is_some() => LISTEN_REQUEST,
            "board" | "adapter_check" | "listen_29" => return Err("Run a fresh USB watch before board review.".into()),
            "release" => {
                *current = None;
                return Ok(json!({"state":"idle"}).to_string());
            }
            other => bench_actions()
                .find(|(_, name)| *name == other)
                .map(|(kind, _)| *kind)
                .ok_or("Expected current, identify, vin29, survey, inspection, parts, archive, address, media, freeze, freeze29, calibration, obd29, readiness29, fault29, cal29, telemetry, telemetry29, timeline, heater, parking, body, board, adapter_check, listen_29 or release")?,
        };
        if let Some(request) = current.as_mut()
            && request.view().status["state"] != "closed"
        {
            return Err("Release the previous request first".into());
        }
        let p = Pending::start(action, kind, selection, board).map_err(
            |_| "Open RR Diagnostics on this account and enable local requests in AI connection.",
        )?;
        // A fast reply must still be read through coverage after the request.
        let status = json!({"state":"waiting","action":p.action,"code":p.code});
        *current = Some(p);
        Ok(status.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_recording(kind: u8, flags: u8, bytes: &[u8]) -> io::Result<Outcome> {
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[flags]).unwrap();
        writer
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .unwrap();
        writer.write_all(bytes).unwrap();
        receive(reader, kind, Instant::now() + REQUEST, None)
    }

    #[test]
    fn listen_29_requires_fresh_usb_and_only_accepts_typed_counts() {
        let client = AppClient::default();
        assert!(
            client
                .request("listen_29".into())
                .unwrap_err()
                .contains("USB watch")
        );
        assert_eq!(client.snapshot().status["state"], "idle");
        for counts in [[0u16; 4], [500, 33, 490, 35], [0, 0, 50000, 1]] {
            let bytes: Vec<_> = counts.into_iter().flat_map(u16::to_be_bytes).collect();
            let Outcome::Ready(Payload::Reception(received), _) =
                read_recording(LISTEN_REQUEST, LISTEN_REPLY, &bytes).unwrap()
            else {
                panic!()
            };
            assert_eq!(received, counts);
            for kind in [b'C', BOARD_REQUEST, ADAPTER_REQUEST, b'T'] {
                assert!(read_recording(kind, LISTEN_REPLY, &bytes).is_err());
            }
            for flag in 0..LISTEN_REPLY {
                assert!(read_recording(LISTEN_REQUEST, flag, &bytes).is_err());
            }
        }
        for counts in [
            [0u16, 1, 0, 0],
            [1, 0, 0, 0],
            [0, 0, 1, 2],
            [1, 1, 50000, 1],
            [65535, 1, 65535, 1],
        ] {
            let bytes: Vec<_> = counts.into_iter().flat_map(u16::to_be_bytes).collect();
            assert!(read_recording(LISTEN_REQUEST, LISTEN_REPLY, &bytes).is_err());
        }
        for size in [0, 7, 9, BOARD_BYTES] {
            assert!(read_recording(LISTEN_REQUEST, LISTEN_REPLY, &vec![0; size]).is_err());
        }
    }

    #[test]
    fn board_request_requires_a_watch_even_for_native_clients() {
        let client = AppClient::default();
        assert!(
            client
                .request("board".into())
                .unwrap_err()
                .contains("USB watch")
        );
        assert_eq!(client.snapshot().status["state"], "idle");
    }

    #[test]
    fn address_receive_requires_complete_rechecked_results_and_correct_grant() {
        let log = include_bytes!("../../tests/fixtures/address.log");
        for flags in [0, 2] {
            let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                read_recording(b'D', flags, log).unwrap()
            else {
                panic!("Missing address scan");
            };
            assert_eq!(received, flags);
            assert_eq!(a.address_results.len(), 20);
            assert!(read_recording(b'S', flags, log).is_err());
            assert!(read_recording(b'I', flags, log).is_err());
        }
        let partial = crate::annotate_scan(
            include_str!("../../tests/survey.log").into(),
            "Incomplete session · Stopped by operator · 13 received frames".into(),
            "survey".into(),
            2008,
        );
        assert!(read_recording(b'S', 2, partial.as_bytes()).is_ok());
        for flags in [1, 3, 4] {
            assert!(read_recording(b'D', flags, log).is_err());
            assert!(read_recording(b'S', flags, partial.as_bytes()).is_err());
        }
        for invalid in [
            &b"\xff"[..],
            &[],
            &log[..log.len() - 10],
            partial.as_bytes(),
            include_bytes!("../../tests/fixtures/inspection.log"),
            include_bytes!("../../tests/survey.log"),
        ] {
            assert!(read_recording(b'D', 0, invalid).is_err());
        }
    }

    #[test]
    fn ds2_receive_rechecks_scope_origin_and_flags() {
        let log = include_str!("../../tests/fixtures/body.jsonl").replace("synthetic", "recording");
        let Outcome::Ready(Payload::Capture(a, 0, None, None), _) =
            read_recording(b'Y', 0, log.as_bytes()).unwrap()
        else {
            panic!("Missing DS2 result");
        };
        assert_eq!(a.body_memory.as_ref().unwrap().module, "BPM");
        for kind in [b'R', b'H', b'K', b'V', b'D', b'F', b'S'] {
            assert!(read_recording(kind, 0, log.as_bytes()).is_err());
        }
        for flags in [1, 2, 3, 4] {
            assert!(read_recording(b'Y', flags, log.as_bytes()).is_err());
        }
        for origin in ["reference", "incomplete", "synthetic"] {
            assert!(read_recording(b'Y', 0, log.replace("recording", origin).as_bytes()).is_err());
        }
        for invalid in [&log.as_bytes()[..log.len() - 10], &[0xff][..], &[]] {
            assert!(read_recording(b'Y', 0, invalid).is_err());
        }
    }

    #[test]
    fn vin29_receive_requires_own_review_and_recognized_repeated_vin() {
        let log = include_str!("../../tests/fixtures/vin29.log");
        for flags in [0, 2] {
            for kind in [b'O', b'C'] {
                let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                    read_recording(kind, flags, log.as_bytes()).unwrap()
                else {
                    panic!("Missing 29-bit OBD VIN read")
                };
                assert_eq!(received, flags);
                assert_eq!(a.vins, ["SALLMAM738A123456"]);
                let evidence = a.vin_search.as_ref().unwrap();
                assert!(evidence.step.is_none());
                assert_eq!(evidence.profile.as_ref().unwrap().year, 2008);
                assert_eq!(evidence.source.as_deref(), Some("hs0 18DAF110"));
                assert!(a.faults.is_empty() && a.calibrations.is_empty());
            }
            for kind in [b'V', b'L', b'K', b'J', b'E', b'Z', b'X', b'D', b'S'] {
                assert!(read_recording(kind, flags, log.as_bytes()).is_err());
            }
        }
        for flags in [1, 3, 4, 255] {
            assert!(read_recording(b'O', flags, log.as_bytes()).is_err());
        }
        for invalid in [
            &b"\xff"[..],
            &[],
            &log.as_bytes()[..log.len() - 1],
            include_bytes!("../../tests/fixtures/identify.log"),
            include_bytes!("../../tests/fixtures/cal29.log"),
        ] {
            assert!(read_recording(b'O', 0, invalid).is_err());
        }
        for invalid in [
            log.replace("vin29", "identify"),
            log.replacen("2241313233343536", "2241313233343537", 1),
            log.replace("hs0", "ms0"),
            log.replace("18DAF110", "7E8"),
            log.replace(
                r#""cleanup_uncertain":false"#,
                r#""cleanup_uncertain":true"#,
            ),
        ] {
            assert_ne!(invalid, log);
            assert!(read_recording(b'O', 0, invalid.as_bytes()).is_err());
        }
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[0, 0, 0, 16, 1]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let Err(error) = receive(reader, b'O', Instant::now() + REQUEST, None) else {
            panic!("Oversized VIN read")
        };
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn cal29_receive_checks_size_flags_scope_and_evidence() {
        let log = include_bytes!("../../tests/fixtures/cal29.log");
        for flags in [0, 2] {
            for kind in [b'L', b'C'] {
                let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                    read_recording(kind, flags, log).unwrap()
                else {
                    panic!("Missing calibration read")
                };
                assert_eq!(received, flags);
                assert!(!a.calibrations.is_empty());
                assert!(a.vins.is_empty() && a.faults.is_empty() && a.samples.is_empty());
            }
            for kind in [
                b'K', b'J', b'E', b'F', b'P', b'V', b'I', b'D', b'A', b'S', b'Y',
            ] {
                assert!(read_recording(kind, flags, log).is_err());
            }
        }
        for flags in [1, 3, 4, 255] {
            assert!(read_recording(b'L', flags, log).is_err());
        }
        for invalid in [
            &log[..log.len() / 2],
            &b"\xff"[..],
            &[],
            include_bytes!("../../tests/fixtures/obd-calibration.log"),
            include_bytes!("../../tests/fixtures/obd29.log"),
            include_bytes!("../../tests/fixtures/fault29.log"),
        ] {
            assert!(read_recording(b'L', 0, invalid).is_err());
        }
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[0, 0, 0, 128, 1]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let Err(error) = receive(reader, b'L', Instant::now() + REQUEST, None) else {
            panic!("oversized grant")
        };
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn fault29_receive_checks_size_flags_scope_and_evidence() {
        let log = include_bytes!("../../tests/fixtures/fault29.log");
        for flags in [0, 2] {
            for kind in [b'J', b'C'] {
                let Outcome::Ready(Payload::Capture(a, received, None, Some(report)), _) =
                    read_recording(kind, flags, log).unwrap()
                else {
                    panic!("Missing fault report")
                };
                assert_eq!(received, flags);
                assert_eq!(a.faults.len(), 5);
                assert_eq!(report["sources"]["hs0 18DAF110"]["stored"], 3);
                assert_eq!(report["sources"]["hs0 18DAF118"]["pending"], 0);
                assert!(report["sources"]["hs0 18DAF118"]["permanent"].is_null());
            }
            for kind in [b'E', b'F', b'P', b'K', b'V', b'I', b'D', b'A', b'S', b'Y'] {
                assert!(read_recording(kind, flags, log).is_err());
            }
        }
        for flags in [1, 3, 4, 255] {
            assert!(read_recording(b'J', flags, log).is_err());
        }
        for invalid in [
            &log[..log.len() / 2],
            &b"\xff"[..],
            &[],
            include_bytes!("../../tests/fixtures/obd29.log"),
        ] {
            assert!(read_recording(b'J', 0, invalid).is_err());
        }
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[0, 0, 2, 0, 1]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let Err(error) = receive(reader, b'J', Instant::now() + REQUEST, None) else {
            panic!("oversized grant")
        };
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn telemetry29_receive_checks_flags_scope_and_evidence() {
        let log = include_bytes!("../../tests/fixtures/telemetry29.log");
        for flags in [0, 2] {
            for kind in [b'X', b'C'] {
                let Outcome::Ready(
                    Payload::Capture(a, received, Some(Mode01Evidence::Recording), None),
                    _,
                ) = read_recording(kind, flags, log).unwrap()
                else {
                    panic!("Missing 29-bit telemetry recording")
                };
                assert_eq!(received, flags);
                assert_eq!(a.samples.len(), 36);
                assert!(a.vins.is_empty() && a.faults.is_empty() && a.telemetry_sources.is_empty());
            }
            for kind in [
                b'E', b'P', b'J', b'L', b'Z', b'F', b'K', b'V', b'I', b'D', b'A', b'S', b'Y',
            ] {
                assert!(read_recording(kind, flags, log).is_err());
            }
        }
        for flags in [1, 3, 4, 255] {
            assert!(read_recording(b'X', flags, log).is_err());
        }
        for invalid in [
            &b"\xff"[..],
            &[],
            &log[..log.len() - 10],
            include_bytes!("../../tests/fixtures/obd29.log"),
            include_bytes!("../../tests/fixtures/obd-telemetry.log"),
        ] {
            assert!(read_recording(b'X', 0, invalid).is_err());
        }
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[0, 0, 0, 0x40, 1]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let Err(error) = receive(reader, b'X', Instant::now() + REQUEST, None) else {
            panic!("oversized grant")
        };
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn readiness29_receive_checks_size_flags_scope_and_evidence() {
        let log = include_bytes!("../../tests/fixtures/readiness29.log");
        for flags in [0, 2] {
            for kind in [b'q', b'C'] {
                let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                    read_recording(kind, flags, log).unwrap()
                else {
                    panic!("Missing readiness evidence");
                };
                assert_eq!(received, flags);
                assert_eq!(a.readiness.len(), 2);
                assert!(a.vins.is_empty() && a.faults.is_empty());
            }
            for kind in [b'Q', b'E', b'X', b'J', b'L', b'O', b'P', b'Z', b'S'] {
                assert!(read_recording(kind, flags, log).is_err());
            }
        }
        for flags in [1, 3, 4, 255] {
            assert!(read_recording(b'q', flags, log).is_err());
        }
        for invalid in [
            &b"\xff"[..],
            &[],
            &log[..log.len() - 1],
            include_bytes!("../../tests/fixtures/obd29.log"),
            include_bytes!("../../tests/fixtures/telemetry29.log"),
            include_bytes!("../../tests/fixtures/fault29.log"),
        ] {
            assert!(read_recording(b'q', 0, invalid).is_err());
        }
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[0, 0, 0, 0x40, 1]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let Err(error) = receive(reader, b'q', Instant::now() + REQUEST, None) else {
            panic!("Oversized readiness grant")
        };
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn obd29_receive_checks_size_flags_scope_and_evidence() {
        let log = include_bytes!("../../tests/fixtures/obd29.log");
        for flags in [0, 2] {
            let Outcome::Ready(
                Payload::Capture(a, received, Some(Mode01Evidence::Snapshot), None),
                _,
            ) = read_recording(b'E', flags, log).unwrap()
            else {
                panic!("Missing emissions read")
            };
            assert_eq!(received, flags);
            assert_eq!(a.samples.len(), 7);
            assert!(a.vins.is_empty() && a.faults.is_empty() && a.calibrations.is_empty());
            for kind in [b'X', b'F', b'P', b'K', b'V', b'I', b'D', b'A', b'S', b'Y'] {
                assert!(read_recording(kind, flags, log).is_err());
            }
        }
        for flags in [1, 3, 4, 255] {
            assert!(read_recording(b'E', flags, log).is_err());
        }
        for invalid in [
            &b"\xff"[..],
            &[],
            &log[..log.len() / 2],
            include_bytes!("../../tests/fixtures/obd-calibration.log"),
            include_bytes!("../../tests/fixtures/obd-telemetry.log"),
            include_bytes!("../../tests/fixtures/obd-freeze.log"),
        ] {
            assert!(read_recording(b'E', 0, invalid).is_err());
        }
        // Reject the header itself, before allocating or waiting for payload.
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&[0, 0, 0, 0x40, 1]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        let Err(error) = receive(reader, b'E', Instant::now() + REQUEST, None) else {
            panic!("oversized grant")
        };
        assert_eq!(error.kind(), ErrorKind::Other);
    }

    #[test]
    fn calibration_receive_rechecks_scope_encoding_and_framing() {
        let log = include_bytes!("../../tests/fixtures/obd-calibration.log");
        for flags in [0, 2] {
            let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                read_recording(b'K', flags, log).unwrap()
            else {
                panic!("Missing calibration read");
            };
            assert_eq!(received, flags);
            assert_eq!(a.calibrations.len(), 2);
            assert!(a.calibrations.iter().all(|c| c.paired));
            assert!(a.samples.is_empty() && a.faults.is_empty() && a.vins.is_empty());
            for kind in [b'F', b'P', b'S', b'I', b'D', b'V', b'A'] {
                assert!(read_recording(kind, flags, log).is_err());
            }
        }
        for flags in [1, 3, 4] {
            assert!(read_recording(b'K', flags, log).is_err());
        }
        for invalid in [
            &[0xff][..],
            &log[..log.len() / 2],
            include_bytes!("../../tests/fixtures/obd-freeze.log"),
            include_bytes!("../../tests/fixtures/obd-telemetry.log"),
            include_bytes!("../../tests/fixtures/inspection.log"),
        ] {
            assert!(read_recording(b'K', 0, invalid).is_err());
        }
    }

    #[test]
    fn telemetry_receive_rechecks_scope_encoding_and_framing() {
        let log = include_bytes!("../../tests/fixtures/obd-telemetry.log");
        for flags in [0, 2] {
            let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                read_recording(b'P', flags, log).unwrap()
            else {
                panic!("Missing Mode 01 recording");
            };
            assert_eq!(received, flags);
            assert_eq!(a.samples.len(), 36);
            assert!(a.obd_frames.is_empty() && a.faults.is_empty() && a.vins.is_empty());
        }
        for flags in [1, 3, 4] {
            assert!(read_recording(b'P', flags, log).is_err());
        }
        for invalid in [
            &b"\xff"[..],
            &[],
            &log[..log.len() - 10],
            include_bytes!("../../tests/fixtures/obd-freeze.log"),
            include_bytes!("../../tests/fixtures/measurement.log"),
        ] {
            assert!(read_recording(b'P', 0, invalid).is_err());
        }
        assert!(read_recording(b'F', 0, log).is_err());
    }

    #[test]
    fn freeze_receive_rechecks_scope_encoding_and_framing() {
        let read = |flags, bytes: &[u8]| read_recording(b'F', flags, bytes);
        let log = include_bytes!("../../tests/fixtures/obd-freeze.log");
        for flags in [0, 2] {
            let Outcome::Ready(Payload::Capture(a, received, None, None), _) =
                read(flags, log).unwrap()
            else {
                panic!("Missing Mode 02 response");
            };
            assert_eq!(received, flags);
            assert_eq!(a.obd_frames[0].code.as_deref(), Some("P0234"));
            assert!(a.samples.is_empty() && a.faults.is_empty());
        }
        for flags in [1, 3, 4] {
            assert!(read(flags, log).is_err());
        }
        assert!(read(0, b"\xff").is_err());
        assert!(read(0, &[]).is_err());
        assert!(read(0, &log[..log.len() - 10]).is_err());
        assert!(read(0, include_bytes!("../../tests/fixtures/media.log")).is_err());
    }

    #[test]
    fn measurement_replies_check_the_ordered_plan() {
        let single = include_str!("../../tests/fixtures/measurement.log");
        let group = include_str!("../../tests/fixtures/interleaved.log");
        let partial = group
            .lines()
            .take(7)
            .collect::<Vec<_>>()
            .join("\n")
            .replace(r#""incomplete":false"#, r#""incomplete":true"#);
        let read = |kind, flags, log: &str, expected| {
            let (mut writer, reader) = UnixStream::pair().unwrap();
            writer.write_all(&[flags]).unwrap();
            writer.write_all(&(log.len() as u32).to_be_bytes()).unwrap();
            writer.write_all(log.as_bytes()).unwrap();
            receive(reader, kind, Instant::now() + REQUEST, expected)
        };
        let db = crate::Sdd::test_group_library();
        let selection = |keys: &[u32]| Some(db.monitor_plan(2008, "3.6 TDV8", keys).unwrap());
        let plan = || selection(&[0, 2]);
        assert!(read(b'G', 2, group, plan()).is_ok());
        assert!(read(b'G', 2, single, plan()).is_err());
        assert!(read(b'G', 3, group, plan()).is_err());
        assert!(read(b'G', 2, group, selection(&[2, 0])).is_err());
        assert!(read(b'M', 2, group, selection(&[0])).is_err());
        assert!(read(b'M', 2, single, selection(&[0])).is_ok());
        for wrong in [
            single.replace("18DAF110", "18DAF119"),
            single.replace("620504", "620505"),
            single.replace("4D373338", "4D373339"),
            single.replace("05620504", "04620504"),
            single.replace("05620504", "05620505"),
            format!("{single}(3) hs0 18DAF110#037F223100000000\n"),
            group.replace("620505", "620504"),
        ] {
            let grouped = wrong.contains("monitor_dids");
            assert!(
                read(
                    if grouped { b'G' } else { b'M' },
                    2,
                    &wrong,
                    if grouped { plan() } else { selection(&[0]) }
                )
                .is_err()
            );
        }
        // Partial captures retain their warning. A separate current-session
        // approval still permits sharing an existing measurement recording.
        for (kind, expected) in [(b'G', plan()), (b'C', None)] {
            let Outcome::Ready(Payload::Capture(a, 2, None, None), _) =
                read(kind, 2, &partial, expected).unwrap()
            else {
                panic!("Missing grouped measurement");
            };
            assert!(a.scan_outcome.as_ref().unwrap().incomplete);
        }
    }
}
