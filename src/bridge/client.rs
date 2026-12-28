use super::*;
use crate::{Analysis, inspect_log};
use serde_json::{Value, json};

#[derive(Default)]
pub struct AppClient(Mutex<Option<Pending>>);

pub struct SessionView {
    pub capture: Option<Arc<Analysis>>,
    pub raw: bool,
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
    Capture(Arc<Analysis>, u8),
    Board(crate::BoardReport),
}
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
fn receive(mut socket: UnixStream, kind: u8, expires: Instant) -> io::Result<Outcome> {
    socket.set_read_timeout(Some(REQUEST))?;
    let mut header = [0; 5];
    socket.read_exact(&mut header)?;
    let size = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
    let board = kind == b'B';
    let valid = if board {
        header[0] == BOARD_REPLY && size == BOARD_BYTES
    } else if kind == b'T' {
        header[0] == 1 && (1..=TIMELINE_LIMIT).contains(&size)
    } else if matches!(kind, b'I' | b'A') {
        matches!(header[0], 0 | 2) && (1..=LIMIT).contains(&size)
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
    let payload = if board {
        Payload::Board(
            crate::BoardReport::decode(&bytes)
                .ok_or_else(|| io::Error::other("Invalid board report"))?,
        )
    } else {
        let log = String::from_utf8(bytes).map_err(|_| io::Error::other("Invalid encoding"))?;
        if kind == b'A' && !crate::capture::media_log(&log) {
            return Err(io::Error::other("Expected media scan log"));
        }
        if kind == b'I' && !crate::capture::inspection_log(&log) {
            return Err(io::Error::other("Expected detailed scan log"));
        }
        let data = if kind == b'T' {
            crate::capture::timeline::recording(&log)
                .ok_or_else(|| io::Error::other("Expected a complete raw timeline"))?
        } else {
            inspect_log(log, header[0] & 1 != 0)
        };
        if kind == b'V'
            && data
                .vin_search
                .as_ref()
                .and_then(|v| v.profile.as_ref())
                .is_none()
        {
            return Err(io::Error::other("Expected VIN search log"));
        }
        Payload::Capture(Arc::new(data), header[0])
    };
    if Instant::now() >= expires {
        return Err(ErrorKind::TimedOut.into());
    }
    Ok(Outcome::Ready(payload, Instant::now() + GRANT))
}
impl Pending {
    fn start(action: String, kind: u8, selection: Option<RelayMeasurement>) -> io::Result<Self> {
        let home = std::env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?;
        let mut header = [kind; 5];
        File::open("/dev/urandom")?.read_exact(&mut header[1..])?;
        let code = format!(
            "{:08X}",
            u32::from_be_bytes(header[1..].try_into().unwrap())
        );
        let mut socket = UnixStream::connect(endpoint(Path::new(&home), false)?)?;
        let mut message = header.to_vec();
        if let Some(m) = selection {
            let code = ENGINES
                .iter()
                .position(|v| *v == m.engine)
                .ok_or(ErrorKind::InvalidInput)?;
            message.extend(m.year.to_be_bytes());
            message.push(code as u8);
            message.extend(m.key.to_be_bytes());
        }
        socket.write_all(&message)?;
        let reader = socket.try_clone()?;
        let outcome = Arc::new(Mutex::new(Outcome::Waiting));
        let result = outcome.clone();
        let expires = Instant::now() + REQUEST;
        std::thread::Builder::new().spawn(move || {
            let value = receive(reader, kind, expires).unwrap_or(Outcome::Closed);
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
                    Payload::Capture(data, flags) => {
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
impl AppClient {
    pub fn snapshot(&self) -> SessionView {
        self.0
            .lock()
            .unwrap()
            .as_mut()
            .map(Pending::view)
            .unwrap_or(SessionView {
                capture: None,
                raw: false,
                status: json!({"state":"idle"}),
            })
    }
    pub fn request(&self, action: String) -> Result<String, String> {
        self.submit(action, None)
    }
    pub fn request_measurement(&self, m: RelayMeasurement) -> Result<String, String> {
        self.submit("measurement".into(), Some(m))
    }
    fn submit(
        &self,
        action: String,
        selection: Option<RelayMeasurement>,
    ) -> Result<String, String> {
        let mut current = self.0.lock().unwrap();
        let kind = match action.as_str() {
            "measurement" if selection.is_some() => b'M',
            "current" => b'C',
            "identify" => b'V',
            "survey" => b'S',
            "inspection" => b'I',
            "media" => b'A',
            "timeline" => b'T',
            "board" => b'B',
            "release" => {
                *current = None;
                return Ok(json!({"state":"idle"}).to_string());
            }
            _ => {
                return Err(
                    "Expected current, identify, survey, inspection, media, timeline, board or release"
                        .into(),
                );
            }
        };
        if let Some(request) = current.as_mut()
            && request.view().status["state"] != "closed"
        {
            return Err("Release the previous request first".into());
        }
        let p = Pending::start(action, kind, selection).map_err(
            |_| "Open RR Diagnostics on this account and enable local requests in AI connection.",
        )?;
        // A fast reply must still be read through coverage after the request.
        let status = json!({"state":"waiting","action":p.action,"code":p.code});
        *current = Some(p);
        Ok(status.to_string())
    }
}
