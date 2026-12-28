//! MY07 DS2 memory layouts. See docs/body-ds2.md for evidence and limits.
//! Each method reads through the same callback on a recording and on a bench.
//! Only a completed recording can qualify a closed sequence of bench reads.
use super::{Analysis, ds2};
use crate::gateway::hex;
use serde::Deserialize;

#[derive(Debug, uniffi::Record, serde::Serialize)]
pub struct BodyMemory {
    pub module: String,
    pub source: String,
    pub year: u16,
    pub engine: String,
    pub origin: String,
    pub faults: Vec<BodyFault>,
}

#[derive(Debug, uniffi::Record, serde::Serialize)]
pub struct BodyFault {
    pub code: String,
    pub raw: String,
    pub present_bit: Option<bool>,
    pub occurrences: Option<u8>,
    pub block: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    event: String,
    version: u8,
    protocol: String,
    pin: u8,
    module: String,
    vin: String,
    origin: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    t: f64,
    dir: String,
    data: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Id,
    Rain,
    Block(u8),
}
impl Read {
    fn frame(self, node: u8) -> Vec<u8> {
        match self {
            Self::Id => vec![node, 4, 0, node ^ 4],
            Self::Rain => vec![node, 4, 4, node],
            Self::Block(n) => vec![node, 5, 4, n, node ^ 5 ^ 4 ^ n],
        }
    }
}

const WRONG: &str = "Unexpected DS2 body module request or reply.";
const SIZE: &str = "DS2 body record sizes or counts do not agree.";
const MAX_LOG: usize = 65536;
const LIGHT_BLOCKS: [u8; 10] = [1, 2, 3, 4, 5, 7, 8, 9, 11, 12];

fn payload(node: u8, reply: &[u8]) -> Result<&[u8], String> {
    if !ds2::valid(reply) || reply[0] != node || reply[2] != 0xa0 {
        return Err("Missing, negative or malformed DS2 body reply.".into());
    }
    Ok(&reply[3..reply.len() - 1])
}

fn one(data: &[u8]) -> Result<u8, String> {
    match data {
        [value] => Ok(*value),
        _ => Err(SIZE.into()),
    }
}

fn memory(
    module: &str,
    max_blocks: usize,
    mut read: impl FnMut(Read) -> Result<Vec<u8>, String>,
) -> Result<Vec<BodyFault>, String> {
    let mut faults = vec![];
    if module == "RAIN" {
        let n = one(&read(Read::Rain)?)?;
        if n != 0 {
            faults.push(BodyFault {
                code: format!("0x{n:04X}"),
                raw: hex(&[n]),
                block: 0,
                present_bit: None,
                occurrences: None,
            });
        }
        return Ok(faults);
    }
    let limit = match module {
        "BPM" => 32,
        "SCLM" => 20,
        "HVAC" => 16,
        "LCM" => 64,
        _ => return Err(WRONG.into()),
    };
    let total = one(&read(Read::Block(0))?)?;
    if total > limit {
        return Err("DS2 body count exceeds the supported limit.".into());
    }
    if total == 0 {
        return Ok(faults);
    }
    let page = if module == "BPM" { 16 } else { 10 };
    let blocks = match module {
        "LCM" => LIGHT_BLOCKS.to_vec(),
        "HVAC" => (1..=total).collect(),
        _ => (1..=total.div_ceil(page)).collect(),
    };
    if blocks.len() > max_blocks {
        return Err("DS2 body count needs reads outside the reference. Stopped.".into());
    }
    for block in blocks {
        let data = read(Read::Block(block))?;
        let (&header, bytes) = data.split_first().ok_or(SIZE)?;
        if module == "HVAC" {
            if header != total || bytes.len() != 3 {
                return Err(SIZE.into());
            }
        } else {
            // Light controller blocks have their own counts. For paged
            // memories require the demonstrated, unpadded page length.
            let expected = if module == "LCM" {
                header
            } else {
                (total - (block - 1) * page).min(page)
            };
            if header != expected || bytes.len() != usize::from(expected) * 2 {
                return Err(SIZE.into());
            }
        }
        for r in bytes.chunks_exact(if module == "HVAC" { 3 } else { 2 }) {
            let flags = r[1];
            let number = match module {
                "BPM" => u16::from(r[0]) | (u16::from(flags & 0xc0) << 2),
                "HVAC" => u16::from_be_bytes([r[0], flags & 15]),
                _ => u16::from(r[0]),
            };
            let code = format!("0x{number:04X}");
            if faults.iter().any(|f| f.code == code) {
                return Err("Ambiguous duplicate DS2 body code.".into());
            }
            if faults.len() >= usize::from(total) {
                return Err(SIZE.into());
            }
            faults.push(BodyFault {
                code,
                raw: hex(r),
                block,
                occurrences: matches!(module, "BPM" | "SCLM").then_some(flags & 31),
                present_bit: Some(if module == "HVAC" {
                    flags & 0xc0 == 0x40
                } else {
                    flags & 0x20 != 0
                }),
            });
        }
    }
    if faults.len() != usize::from(total) {
        return Err(SIZE.into());
    }
    Ok(faults)
}

struct Parsed {
    memory: BodyMemory,
    vin: String,
    node: u8,
    identity: Option<Vec<u8>>,
    reads: Vec<Read>,
}

fn parse(log: &str, a: &Analysis) -> Option<Parsed> {
    if log.len() > MAX_LOG
        || a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || a.sequence_gaps != 0
        || !(1..=18).contains(&a.packets.len())
    {
        return None;
    }
    let mut lines = log.lines();
    let h: Header = serde_json::from_str(lines.next()?).ok()?;
    if h.event != "session"
        || h.version != 1
        || h.pin != 8
        || h.protocol != "DS2"
        || !matches!(h.origin.as_str(), "recording" | "reference" | "synthetic")
        || h.vin.len() != 17
        || h.vin.bytes().any(|b| b.is_ascii_lowercase())
    {
        return None;
    }
    let profile = crate::identify(h.vin.clone())?;
    if !(2007..=2009).contains(&profile.year) {
        return None;
    }
    // read_json already verified reply framing, pairing, echo and 5 s window.
    // Also require a strict schema, global chronology and exact TX sequence.
    let mut requests = vec![];
    let mut last = 0.;
    for line in lines {
        let row: Row = serde_json::from_str(line).ok()?;
        if !(last..1e11).contains(&row.t) {
            return None;
        }
        last = row.t;
        if row.dir == "tx" {
            requests.push(ds2::octets(&row.data)?);
        }
    }
    if requests.len() != a.packets.len() {
        return None;
    }
    let node = *requests.first()?.first()?;
    if matches!(node, 0 | 0xf1 | 0xff) {
        return None;
    }
    let mut reads = vec![];
    let identified = requests[0] == Read::Id.frame(node);
    if h.origin == "recording" && !identified {
        return None;
    }
    let mut pairs = requests.iter().zip(&a.packets);
    let identity = if identified {
        let (_, reply) = pairs.next()?;
        let data = payload(node, &reply.bytes).ok()?;
        if data.len() < 6 || data.iter().all(|b| matches!(*b, 0 | 255)) {
            return None;
        }
        reads.push(Read::Id);
        Some(reply.bytes.clone())
    } else {
        None
    };
    let faults = memory(&h.module, pairs.len().saturating_sub(1), |step| {
        let (req, reply) = pairs.next().ok_or(WRONG)?;
        if *req != step.frame(node) || identity.as_ref() == Some(&reply.bytes) {
            return Err(WRONG.into());
        }
        reads.push(step);
        Ok(payload(node, &reply.bytes)?.to_vec())
    })
    .ok()?;
    if pairs.next().is_some() {
        return None;
    }
    Some(Parsed {
        vin: h.vin,
        node,
        identity,
        reads,
        memory: BodyMemory {
            module: h.module,
            source: format!("DS2 {node:02X}"),
            year: profile.year,
            engine: profile.engine,
            origin: h.origin,
            faults,
        },
    })
}

pub(super) fn recorded(log: &str, a: &Analysis, expected: Option<&Reference>) -> bool {
    let Some(result) = parse(log, a) else {
        return false;
    };
    result.memory.origin == "recording"
        && expected.is_none_or(|r| {
            r.module == result.memory.module
                && r.node == result.node
                && r.vin == result.vin
                && result.identity.as_ref() == Some(&r.identity)
                && r.reads.starts_with(&result.reads)
        })
}

pub(super) fn annotate(log: &str, a: &mut Analysis) {
    if let Some(parsed) = parse(log, a) {
        let m = parsed.memory;
        a.events.push(format!(
            "{} · {} candidate · {} · {} local records · current state unverified",
            m.source,
            m.module,
            m.origin,
            m.faults.len()
        ));
        a.body_memory = Some(m);
    }
}

pub(crate) struct Reference {
    pub(crate) module: String,
    pub(crate) vin: String,
    node: u8,
    identity: Vec<u8>,
    reads: Vec<Read>,
}
impl Reference {
    pub(crate) fn load(log: &str, year: u16, engine: &str) -> Result<Self, String> {
        let missing = "Use an independent, complete pin 8 body reference with identification.";
        if log.len() > MAX_LOG {
            return Err(missing.into());
        }
        let p = parse(log, &ds2::read_json(log)).ok_or(missing)?;
        if p.memory.origin != "reference" || p.memory.year != year || p.memory.engine != engine {
            return Err("Select an independent reference for the selected year and engine.".into());
        }
        Ok(Self {
            module: p.memory.module,
            vin: p.vin,
            node: p.node,
            identity: p.identity.ok_or(missing)?,
            reads: p.reads,
        })
    }

    pub(crate) fn review(&self) -> String {
        let frames = self
            .reads
            .iter()
            .map(|r| hex(&r.frame(self.node)))
            .collect::<Vec<_>>()
            .join("  ");
        format!(
            "{} · VIN {} (file label) · DS2 {:02X} · identification and fault memory\nExpected ID reply {}\nPermitted reads {}",
            self.module,
            self.vin,
            self.node,
            hex(&self.identity),
            frames
        )
    }

    pub(crate) fn run(
        &self,
        mut exchange: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    ) -> Result<Vec<BodyFault>, String> {
        let mut allowed = self.reads.iter();
        let mut ask = |step: Read| -> Result<Vec<u8>, String> {
            if allowed.next() != Some(&step) {
                return Err("DS2 body request exceeds the reference. Stopped.".into());
            }
            let req = step.frame(self.node);
            let bytes = exchange(&req)?;
            let reply = bytes.strip_prefix(req.as_slice()).unwrap_or(&bytes);
            let data = payload(self.node, reply)?;
            if step == Read::Id {
                if reply != self.identity {
                    return Err(
                        "DS2 body identity differs from reference. Fault reads withheld.".into(),
                    );
                }
            } else if reply == self.identity {
                return Err(WRONG.into());
            }
            Ok(data.to_vec())
        };
        ask(Read::Id)?;
        memory(&self.module, self.reads.len().saturating_sub(2), ask)
    }
}
