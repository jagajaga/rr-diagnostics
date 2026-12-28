use ecu_diagnostics::dtc::{DTC, DTCFormatType, DtcStatusByte};
use std::collections::{BTreeSet, HashMap};

#[derive(uniffi::Record, Default, Debug)]
pub struct Analysis {
    pub responders: Vec<String>,
    pub vins: Vec<String>,
    pub events: Vec<String>,
    pub samples: Vec<Reading>,
    pub skipped: u32,
    pub damaged: u32,
}
#[derive(uniffi::Record, Debug)]
pub struct Reading {
    pub time: f64,
    pub source: String,
    pub signal: String,
    pub value: f64,
}

fn dtc(bytes: &[u8]) -> String {
    DTC {
        format: DTCFormatType::Iso15031_6,
        raw: u16::from_be_bytes([bytes[0], bytes[1]]) as u32,
        status: DtcStatusByte::empty(),
    }
    .get_name_as_string()
}

fn pid(data: &[u8]) -> Option<(&'static str, f64)> {
    match data {
        [5, x] => Some(("Coolant °C", f64::from(*x) - 40.)),
        [11, x] => Some(("MAP kPa", (*x).into())),
        [12, a, b] => Some(("RPM", f64::from(u16::from_be_bytes([*a, *b])) / 4.)),
        [13, x] => Some(("Speed km/h", (*x).into())),
        [16, a, b] => Some(("MAF g/s", f64::from(u16::from_be_bytes([*a, *b])) / 100.)),
        [0x42, a, b] => Some(("Voltage V", f64::from(u16::from_be_bytes([*a, *b])) / 1000.)),
        _ => None,
    }
}

fn decode(data: &[u8], source: &str, time: f64, out: &mut Analysis) -> Option<String> {
    match data {
        [0x49, 2, 1, vin @ ..] | [0x62, 0xf1, 0x90, vin @ ..]
            if vin.len() == 17
                && vin.iter().all(|c| {
                    c.is_ascii_digit() || c.is_ascii_uppercase() && !b"IOQ".contains(c)
                }) =>
        {
            let v = std::str::from_utf8(vin).ok()?.to_owned();
            if !out.vins.contains(&v) {
                out.vins.push(v.clone())
            }
            Some(format!("VIN {v}"))
        }
        [0x41, data @ ..] => {
            let (signal, value) = pid(data)?;
            out.samples.push(Reading {
                time,
                source: source.into(),
                signal: signal.into(),
                value,
            });
            Some(format!("{signal}  {value:.2}"))
        }
        [sid @ (0x43 | 0x47 | 0x4a), n, rest @ ..] if rest.len() == 2 * usize::from(*n) => {
            Some(format!(
                "OBD {} ({n})  {}",
                match sid {
                    0x43 => "stored",
                    0x47 => "pending",
                    _ => "permanent",
                },
                rest.chunks_exact(2).map(dtc).collect::<Vec<_>>().join(", ")
            ))
        }
        [0x58, n, rest @ ..] if rest.len() == 3 * usize::from(*n) => Some(format!(
            "KWP candidate ({n})  {}",
            rest.chunks_exact(3)
                .map(|d| format!("{} [{:02X}]", dtc(d), d[2]))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        [0x59, 2, mask, rest @ ..] if rest.len() % 4 == 0 => Some(format!(
            "UDS mask {mask:02X}  {}",
            rest.chunks_exact(4)
                .map(|d| format!("{}-{:02X} [{:02X}]", dtc(d), d[2], d[3]))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        [0x7f, sid, nrc] => Some(format!("Negative response to {sid:02X} · NRC {nrc:02X}")),
        _ => None,
    }
}

struct Pending {
    time: f64,
    total: usize,
    seq: u8,
    buf: Vec<u8>,
}
fn parse(line: &str) -> Option<(f64, String, Vec<u8>)> {
    let mut fields = line.split_whitespace();
    let t = fields
        .next()?
        .strip_prefix('(')?
        .strip_suffix(')')?
        .parse::<f64>()
        .ok()?;
    let bus = fields.next()?;
    let (id, hex) = fields.next()?.split_once('#')?;
    if !t.is_finite()
        || !(0.0..1e11).contains(&t)
        || fields.next().is_some()
        || bus.len() > 16
        || !bus.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !matches!(id.len(), 3 | 8)
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || u32::from_str_radix(id, 16).ok()? > if id.len() == 3 { 0x7ff } else { 0x1fffffff }
        || hex.len() > 16
        || hex.is_empty()
        || hex.len() % 2 != 0
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    Some((t, format!("{bus} {}", id.to_ascii_uppercase()), bytes))
}

// A complete physically addressed K-line frame, including additive checksum.
// Text format: (seconds) kwp headerPayloadChecksum
fn kline(line: &str) -> Option<(f64, String, Vec<u8>)> {
    let mut fields = line.split_whitespace();
    let t = fields
        .next()?
        .strip_prefix('(')?
        .strip_suffix(')')?
        .parse::<f64>()
        .ok()?;
    if !(0.0..1e11).contains(&t) || fields.next()? != "kwp" {
        return None;
    }
    let h = fields.next()?;
    if fields.next().is_some()
        || h.len() % 2 != 0
        || !(10..=520).contains(&h.len())
        || !h.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    let b: Vec<_> = (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect();
    if b[0] >> 6 != 2
        || b[..b.len() - 1].iter().copied().fold(0u8, u8::wrapping_add) != *b.last()?
    {
        return None;
    }
    let n = usize::from(b[0] & 63);
    let (offset, len) = if n == 0 {
        (4, usize::from(b[3]))
    } else {
        (3, n)
    };
    if len == 0 || b.len() != offset + len + 1 {
        return None;
    }
    Some((
        t,
        format!("K-line {:02X}", b[2]),
        b[offset..offset + len].to_vec(),
    ))
}

/// Passive classic CAN, normal addressing. Input must already be filtered
/// to diagnostic response IDs. No flow control is transmitted.
#[uniffi::export]
pub fn analyze(log: String) -> Analysis {
    let mut out = Analysis::default();
    let mut pending = HashMap::<String, Pending>::new();
    let mut sources = BTreeSet::new();
    for (i, line) in log.lines().enumerate() {
        if i >= 100000 {
            out.events.push("Stopped at 100000 lines".into());
            break;
        }
        if line.split_whitespace().nth(1) == Some("kwp") {
            if let Some((t, key, data)) = kline(line) {
                if let Some(msg) = decode(&data, &key, t, &mut out) {
                    out.events.push(format!("{t:.3}  {key}  {msg}"));
                    sources.insert(key);
                } else {
                    out.skipped += 1
                }
            } else {
                out.damaged += 1
            }
            continue;
        }
        let Some((t, key, b)) = parse(line) else {
            out.damaged += 1;
            continue;
        };
        let pci = b[0];
        if pci >> 4 != 2 && pending.remove(&key).is_some() {
            out.damaged += 1
        }
        let data = match pci {
            1..=7 if b.len() > pci as usize => b[1..=pci as usize].to_vec(),
            0x10..=0x1f if b.len() == 8 => {
                let total = usize::from(pci & 15) * 256 + usize::from(b[1]);
                if total < 8 || pending.len() >= 256 {
                    out.damaged += 1;
                    continue;
                }
                pending.insert(
                    key,
                    Pending {
                        time: t,
                        total,
                        seq: 1,
                        buf: b[2..].to_vec(),
                    },
                );
                continue;
            }
            0x20..=0x2f => {
                let Some(mut p) = pending.remove(&key) else {
                    out.damaged += 1;
                    continue;
                };
                let need = (p.total - p.buf.len()).min(7);
                if pci & 15 != p.seq || !(0.0..=1.0).contains(&(t - p.time)) || b.len() <= need {
                    out.damaged += 1;
                    continue;
                }
                p.buf.extend(&b[1..=need]);
                if p.buf.len() < p.total {
                    p.seq = (p.seq + 1) % 16;
                    p.time = t;
                    pending.insert(key, p);
                    continue;
                }
                p.buf
            }
            _ => {
                out.damaged += 1;
                continue;
            }
        };
        if let Some(msg) = decode(&data, &key, t, &mut out) {
            sources.insert(key.clone());
            out.events.push(format!("{t:.3}  {key}  {msg}"))
        } else {
            out.skipped += 1
        }
    }
    out.damaged += pending.len() as u32;
    out.responders = sources.into_iter().collect();
    out
}

/// Compare a single USB endpoint's contiguous binary payload with the
/// GM II envelope. Never infer adapter identity or replay bytes.
#[uniffi::export]
pub fn inspect_stream(bytes: Vec<u8>) -> String {
    let mut pos = 0;
    let mut lines = vec![];
    let mut can = String::new();
    while pos < bytes.len() && lines.len() < 100000 {
        let raw = &bytes[pos..];
        if raw.len() < 16 {
            break;
        }
        let n = u16::from_le_bytes([raw[0], raw[1]]);
        if n < 12
            || n ^ 0x51e6 != u16::from_le_bytes([raw[2], raw[3]])
            || raw.len() < 4 + n as usize
        {
            break;
        }
        let body = &raw[4..4 + n as usize];
        let word = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
        let src = word(2);
        lines.push(format!(
            "{pos:08X}   {src:04X} → {:04X}   cmd {:04X}   seq {:04X}   {n} bytes",
            word(0),
            word(4),
            word(6)
        ));
        if word(4) == 9
            && word(0) == 0
            && matches!(src, 0x0501 | 0x0601)
            && body.len() >= 29
            && body[12..16] == [0; 4]
        {
            let size = word(20) as usize;
            let id = u32::from_be_bytes(body[24..28].try_into().unwrap());
            if (5..=12).contains(&size) && size + 24 == body.len() && id <= 0x7ff {
                let t = u32::from_le_bytes(body[16..20].try_into().unwrap()) as f64 / 1e6;
                let hex = body[28..]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<String>();
                can.push_str(&format!("({t:.6}) res{src:04X} {id:03X}#{hex}\n"));
            }
        }
        pos += n as usize + 4;
    }
    if pos != bytes.len() || lines.is_empty() {
        return format!(
            "Unrecognized, incomplete or oversized stream at offset {pos}. No compatibility inferred."
        );
    }
    let mut text = format!(
        "{} frames match GM II framing only. JLR compatibility unknown.\n{}",
        lines.len(),
        lines.join("\n")
    );
    if !can.is_empty() {
        text.push_str("\nCandidate classic CAN RX frames (unfiltered)\n");
        text.push_str(&can)
    }
    text
}
