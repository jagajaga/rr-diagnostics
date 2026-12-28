//! Strict DS2 reference and response checks for the candidate parking-aid route.
use crate::capture::ds2::{octets, valid};
use serde::Deserialize;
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

pub(crate) struct Reference {
    pub node: u8,
    pub identity: Vec<u8>,
    pub vin: String,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}
// This closed list is the only source of parking-aid requests sent on pin 8.
// The recording is evidence of destination and response, never a send buffer.
pub(crate) fn reads(node: u8) -> [Vec<u8>; 3] {
    [
        vec![node, 4, 0, node ^ 4],
        vec![node, 5, 4, 1, node ^ 5 ^ 4 ^ 1],
        vec![node, 5, 4, 2, node ^ 5 ^ 4 ^ 2],
    ]
}
pub(crate) fn response<'a>(req: &[u8], data: &'a [u8]) -> Result<&'a [u8], String> {
    let b = data.strip_prefix(req).unwrap_or(data);
    if !valid(b) || b[0] != req[0] || b[2] != 0xa0 {
        return Err("Missing, negative, malformed or conflicting DS2 reply".into());
    }
    if req[2] == 0 {
        if b.len() <= 4 || b[3..b.len() - 1].iter().all(|v| matches!(v, 0 | 255)) {
            return Err("No usable DS2 identity".into());
        }
    } else if b.len() != 32 {
        return Err("Expected nine parking-aid records plus one header byte".into());
    }
    Ok(b)
}

impl Reference {
    pub(crate) fn load(log: &str, year: u16, engine: &str) -> Result<Self, String> {
        let (r, blocks, origin) = parse(log)?;
        if blocks.contains(&r.identity) {
            return Err("Ambiguous parking-aid identification reply.".into());
        }
        let p = crate::identify(r.vin.clone()).ok_or("Unknown VIN")?;
        if p.year != year || p.engine != engine || origin != "reference" {
            return Err(
                "Select the matching model year and engine and an independent reference.".into(),
            );
        }
        Ok(r)
    }
    fn review(&self) -> String {
        let requests = reads(self.node)
            .iter()
            .map(|b| hex(b))
            .collect::<Vec<_>>()
            .join("  ");
        format!(
            "PAM · VIN {} (file label) · DS2 {:02X} · identification and two fault blocks\nExpected ID reply {}\nPermitted reads {requests}",
            self.vin,
            self.node,
            hex(&self.identity)
        )
    }
}
fn parse(log: &str) -> Result<(Reference, Vec<Vec<u8>>, String), String> {
    let error = "Use a complete, labelled L322 pin 8 parking-aid JSONL trace.";
    if log.len() > 65536 || log.lines().count() > 1024 {
        return Err(error.into());
    }
    let mut lines = log.lines();
    let h: Header = serde_json::from_str(lines.next().ok_or(error)?).map_err(|_| error)?;
    if h.event != "session"
        || h.version != 1
        || h.pin != 8
        || h.protocol != "DS2"
        || h.module != "PAM"
        || !matches!(h.origin.as_str(), "reference" | "recording")
        || h.vin.len() != 17
        || !h
            .vin
            .bytes()
            .all(|b| (b.is_ascii_uppercase() || b.is_ascii_digit()) && !b"IOQ".contains(&b))
        || !crate::identify(h.vin.clone()).is_some_and(|p| (2007..=2009).contains(&p.year))
    {
        return Err(error.into());
    }
    let mut pairs = Vec::<(Vec<u8>, Vec<u8>, f64)>::new();
    let mut time = 0.;
    for line in lines {
        let row: Row = serde_json::from_str(line).map_err(|_| error)?;
        if !(time..1e11).contains(&row.t) {
            return Err(error.into());
        }
        time = row.t;
        let data = octets(&row.data).ok_or(error)?;
        match row.dir.as_str() {
            "tx" if pairs.len() < 3 => pairs.push((data, vec![], time)),
            "rx" => {
                let (_, bytes, t) = pairs.last_mut().ok_or(error)?;
                if time - *t > 5. || bytes.len() + data.len() > 260 {
                    return Err(error.into());
                }
                bytes.extend(data)
            }
            _ => return Err(error.into()),
        }
    }
    if pairs.len() != 3 {
        return Err(error.into());
    }
    let node = pairs[0].0[0];
    if matches!(node, 0 | 0xf1 | 0xff) {
        return Err(error.into());
    }
    let mut replies = vec![];
    for ((request, bytes, _), expected) in pairs.into_iter().zip(reads(node)) {
        if request != expected {
            return Err("Only DS2 identification followed by fault blocks 1 and 2 at one address is accepted.".into());
        }
        replies.push(response(&expected, &bytes)?.to_vec());
    }
    Ok((
        Reference {
            node,
            identity: replies.remove(0),
            vin: h.vin,
        },
        replies,
        h.origin,
    ))
}
pub(crate) fn recorded(log: &str, expected: Option<&Reference>) -> bool {
    let Ok((result, blocks, origin)) = parse(log) else {
        return false;
    };
    origin == "recording"
        && !blocks.contains(&result.identity)
        && expected.is_none_or(|r| {
            r.node == result.node && r.vin == result.vin && r.identity == result.identity
        })
}

#[uniffi::export]
pub fn gateway_review(log: String, year: u16, engine: String) -> Option<String> {
    Reference::load(&log, year, &engine)
        .ok()
        .map(|r| r.review())
}
pub(crate) fn annotate(log: &str, a: &mut crate::Analysis) {
    if a.damaged != 0 || a.skipped != 0 || a.packets.len() != 3 {
        return;
    }
    let Ok((r, blocks, origin)) = parse(log) else {
        return;
    };
    let label = format!(
        "PAM candidate · {origin} · VIN from file {} · physical route unverified",
        r.vin
    );
    a.events.push(label.clone());
    a.packets[0].description = Some(label);
    for (i, b) in blocks.iter().enumerate() {
        let mut flags = Vec::new();
        for (j, record) in b[4..31].chunks_exact(3).enumerate() {
            if record[1] & 0xc0 != 0 {
                flags.push(format!(
                    "slot {} · {:02X}{}",
                    i * 9 + j + 1,
                    record[1],
                    if record[1] & 0x40 != 0 {
                        " · present bit"
                    } else {
                        ""
                    }
                ));
            }
        }
        let text = format!(
            "PAM candidate · block {} · {}",
            i + 1,
            if flags.is_empty() {
                "no flagged slots".into()
            } else {
                flags.join(", ")
            }
        );
        a.packets[i + 1].description = Some(text.clone());
        a.events.push(text);
    }
}
