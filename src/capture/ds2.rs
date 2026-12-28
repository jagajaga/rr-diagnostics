//! Passive classical DS2 framing. No command construction or ECU-specific semantics.
//! Version 1 JSONL contains directions and serial chunks, including optional local echo.
use super::{Analysis, Packet};
use std::collections::BTreeSet;

pub(crate) fn octets(s: &str) -> Option<Vec<u8>> {
    if s.is_empty()
        || s.len() > 1020
        || s.len() % 2 != 0
        || !s.bytes().all(|x| x.is_ascii_hexdigit())
    {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
pub(crate) fn valid(b: &[u8]) -> bool {
    b.len() >= 4 && usize::from(b[1]) == b.len() && b.iter().fold(0u8, |a, b| a ^ b) == 0
}
pub(super) fn record(t: f64, b: Vec<u8>, out: &mut Analysis, sources: &mut BTreeSet<String>) {
    let source = format!("DS2 {:02X}", b[0]);
    let msg = format!(
        "DS2 response candidate · status {:02X} · {} payload bytes · module unverified",
        b[2],
        b.len() - 4
    );
    if b[2] == 0xa0 {
        sources.insert(source.clone());
    } else {
        out.skipped += 1
    }
    out.events.push(format!("{t:.4}  {source}  {msg}"));
    // Keep the entire wire frame. It must not pass through OBD, UDS or KWP decoding.
    out.packets.push(Packet {
        source,
        time: t,
        bytes: b,
        description: Some(msg),
    });
}
pub(super) fn line(line: &str, out: &mut Analysis, sources: &mut BTreeSet<String>) {
    let parse = || {
        let mut f = line.split_whitespace();
        let t = f
            .next()?
            .strip_prefix('(')?
            .strip_suffix(')')?
            .parse::<f64>()
            .ok()?;
        if !(0.0..1e11).contains(&t) || f.next()? != "ds2" {
            return None;
        }
        let b = octets(f.next()?)?;
        (f.next().is_none() && valid(&b)).then_some((t, b))
    };
    if let Some((t, b)) = parse() {
        record(t, b, out, sources)
    } else {
        out.damaged += 1
    }
}
pub(super) fn json_header(line: &str) -> bool {
    if !line.trim_start().starts_with('{') {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| {
        v.get("event").and_then(|v| v.as_str()) == Some("session")
            && v.get("version").and_then(|v| v.as_u64()) == Some(1)
    })
}
#[derive(serde::Deserialize)]
struct Chunk {
    t: f64,
    dir: String,
    data: String,
}

#[derive(Default)]
struct Transaction {
    request: Vec<u8>,
    start: f64,
    last: f64,
    echoes: u32,
    buffer: Vec<u8>,
}
impl Transaction {
    fn incomplete(self, out: &mut Analysis) {
        let addr = self.request[0];
        let received = self.buffer.len();
        if received == 0 {
            out.skipped += 1;
            out.events.push(format!(
                "DS2 {addr:02X} · no reply captured · {} echo",
                self.echoes
            ));
        } else {
            out.damaged += 1;
            let declared = self
                .buffer
                .get(1)
                .map(|v| v.to_string())
                .unwrap_or("unknown".into());
            out.events.push(format!("DS2 {addr:02X} · incomplete reply · {received} bytes received · expected {declared}"));
        }
    }
    fn push(&mut self, c: Chunk, b: Vec<u8>) -> Result<Option<Vec<u8>>, ()> {
        if c.t < self.last || c.t - self.start > 5. || b.len() + self.buffer.len() > 510 {
            return Err(());
        }
        self.last = c.t;
        self.buffer.extend(b);
        loop {
            if self.buffer.len() < 2 {
                return Ok(None);
            }
            let size = usize::from(self.buffer[1]);
            if self.buffer[0] != self.request[0] || size < 4 {
                return Err(());
            }
            if self.buffer.len() < size {
                return Ok(None);
            }
            let frame = &self.buffer[..size];
            if !valid(frame) {
                return Err(());
            }
            if frame == self.request {
                if self.echoes > 0 {
                    return Err(());
                }
                self.echoes += 1;
                self.buffer.drain(..size);
                continue;
            }
            if self.buffer.len() != size {
                return Err(());
            }
            return Ok(Some(std::mem::take(&mut self.buffer)));
        }
    }
}

pub(super) fn read_json(log: &str) -> Analysis {
    read_transactions(log, false)
}

// A new host recording has a separate timestamp for each request and
// reply. External reference files can have coarser clock resolution.
pub(super) fn read_recording(log: &str) -> Analysis {
    read_transactions(log, true)
}

fn read_transactions(log: &str, strict: bool) -> Analysis {
    let mut previous_reply = None;
    let mut out = Analysis::default();
    let mut sources = BTreeSet::new();
    let mut tx: Option<Transaction> = None;
    for (i, line) in log.lines().enumerate().skip(1) {
        if i >= 100000 {
            out.truncated = true;
            break;
        }
        let Some((c, data)) = serde_json::from_str::<Chunk>(line).ok().and_then(|c| {
            let data = octets(&c.data)?;
            (0.0..1e11).contains(&c.t).then_some((c, data))
        }) else {
            tx = None;
            out.damaged += 1;
            continue;
        };
        if c.dir == "tx" {
            if strict && previous_reply.is_some_and(|last| c.t <= last) {
                out.damaged += 1;
                return out;
            }
            if let Some(previous) = tx.take() {
                previous.incomplete(&mut out);
            }
            if !valid(&data) {
                out.damaged += 1;
                continue;
            }
            tx = Some(Transaction {
                request: data,
                start: c.t,
                last: c.t,
                ..Default::default()
            });
            continue;
        }
        let Some(mut pending) = tx.take() else {
            out.damaged += 1;
            continue;
        };
        if c.dir != "rx" {
            out.damaged += 1;
            continue;
        }
        let t = c.t;
        match pending.push(c, data) {
            Ok(None) => tx = Some(pending),
            Err(()) => out.damaged += 1,
            Ok(Some(reply)) => {
                if strict && t <= pending.start {
                    out.damaged += 1;
                    return out;
                }
                previous_reply = Some(t);
                out.events.push(format!(
                    "DS2 · request at {:.4} · {} echo · {:.1} ms to last fragment",
                    pending.start,
                    pending.echoes,
                    (t - pending.start) * 1000.
                ));
                record(t, reply, &mut out, &mut sources)
            }
        }
    }
    if let Some(last) = tx {
        last.incomplete(&mut out);
    }
    out.responders = sources.into_iter().collect();
    out
}
