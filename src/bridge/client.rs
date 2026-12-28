use super::*;
use crate::{Analysis, inspect_log};
use serde_json::{Value, json};
use std::sync::Arc;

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
    Ready(Arc<Analysis>, u8, Instant),
    Closed,
}
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
fn receive(mut socket: UnixStream) -> io::Result<Outcome> {
    socket.set_read_timeout(Some(REQUEST))?;
    let mut header = [0; 5];
    socket.read_exact(&mut header)?;
    let size = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
    if size == 0 || size > LIMIT || header[0] > 3 {
        return Err(io::Error::other("Invalid snapshot"));
    }
    socket.set_read_timeout(Some(Duration::from_secs(6)))?;
    let mut bytes = vec![0; size];
    socket.read_exact(&mut bytes)?;
    let log = String::from_utf8(bytes).map_err(|_| io::Error::other("Invalid encoding"))?;
    socket.set_nonblocking(true)?;
    let analysis = inspect_log(log, header[0] & 1 != 0);
    Ok(Outcome::Ready(
        Arc::new(analysis),
        header[0],
        Instant::now() + GRANT,
    ))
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
        std::thread::Builder::new().spawn(move || {
            let value = receive(reader).unwrap_or(Outcome::Closed);
            *result.lock().unwrap() = value;
        })?;
        Ok(Self {
            socket,
            code,
            action,
            outcome,
            expires: Instant::now() + REQUEST,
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
            Outcome::Ready(data, flags, deadline)
                if Instant::now() < *deadline
                    && matches!(self.socket.read(&mut [0]),Err(e) if e.kind()==ErrorKind::WouldBlock) =>
            {
                view.capture = Some(data.clone());
                view.raw = flags & 1 != 0;
                view.status["state"] = json!("ready");
                view.status["synthetic"] = json!(flags & 2 != 0);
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
            "survey" => b'S',
            "release" => {
                *current = None;
                return Ok(json!({"state":"idle"}).to_string());
            }
            _ => return Err("Expected current, survey or release".into()),
        };
        if let Some(request) = current.as_mut()
            && request.view().status["state"] != "closed"
        {
            return Err("Release the previous request first".into());
        }
        let mut p = Pending::start(action, kind, selection).map_err(
            |_| "Open RR Diagnostics on this account and enable local requests in AI connection.",
        )?;
        let status = p.view().status;
        *current = Some(p);
        Ok(status.to_string())
    }
}
