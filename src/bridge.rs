//! One local operator-reviewed request at a time. This protocol carries no
//! adapter arguments, file paths or text for the operator to act on.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    net::Shutdown,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

const LIMIT: usize = 8_388_608;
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
// Only a model profile and a catalogue key cross the socket. The Mac app
// resolves them independently against its private, verified copy.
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
}
impl RelayMeasurement {
    fn decode(b: &[u8]) -> Option<Self> {
        let year = u16::from_be_bytes(b.get(..2)?.try_into().ok()?);
        let engine = ENGINES.get(usize::from(*b.get(2)?))?.to_string();
        let key = u32::from_be_bytes(b.get(3..)?.try_into().ok()?);
        (key < 6837
            && year >= 2007
            && crate::profiles()
                .iter()
                .any(|p| p.year == year && p.engine == engine))
        .then_some(Self { year, engine, key })
    }
}
#[derive(Clone, uniffi::Record)]
pub struct RelayRequest {
    pub id: u64,
    pub code: String,
    pub survey: bool,
    pub measurement: Option<RelayMeasurement>,
    pub shared: bool,
}
struct Peer {
    socket: UnixStream,
    header: [u8; 12],
    used: usize,
    deadline: Instant,
    request: Option<RelayRequest>,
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
                let need = if self.used >= 5 && self.header[0] == b'M' {
                    12
                } else {
                    5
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
            let measurement = match self.header[0] {
                b'C' | b'S' => None,
                b'M' => match RelayMeasurement::decode(&self.header[5..]) {
                    Some(m) => Some(m),
                    None => return false,
                },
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
                    header: [0; 12],
                    used: 0,
                    deadline: Instant::now() + Duration::from_secs(3),
                    request: None,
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
        let (Some(listener), seq) = &mut *self.0.lock().unwrap() else {
            return false;
        };
        let Some(request) = listener.poll(seq) else {
            return false;
        };
        if request.id != id || request.shared {
            return false;
        }
        let peer = listener.peer.as_mut().unwrap();
        let Ok(mut writer) = peer.socket.try_clone() else {
            return false;
        };
        peer.request.as_mut().unwrap().shared = true;
        peer.deadline = Instant::now() + GRANT;
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(5);
            let flags = [(raw as u8) | ((synthetic as u8) << 1)];
            for mut part in [
                &flags[..],
                &(log.len() as u32).to_be_bytes(),
                log.as_bytes(),
            ] {
                while !part.is_empty() {
                    match writer.write(part) {
                        Ok(n) if n > 0 => part = &part[n..],
                        Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < until => {
                            std::thread::sleep(Duration::from_millis(5))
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
pub use client::{AppClient, SessionView};

#[cfg(test)]
mod tests {
    use super::*;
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
        let _invalid = open(b"X1234");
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
        let mut s = open(b"S1234");
        let second = relay.poll().unwrap();
        assert!(second.survey && second.code == first.code && second.id != first.id);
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
