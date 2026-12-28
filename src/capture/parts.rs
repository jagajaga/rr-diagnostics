//! Candidate part references in received UDS replies. No version ordering.
use super::Analysis;
use std::collections::BTreeMap;

#[derive(Debug, uniffi::Record, serde::Serialize)]
pub struct ModulePart {
    pub source: String,
    pub time: f64,
    pub identifier: String,
    pub role: String,
    pub value: Option<String>,
    pub hex: String,
    pub conflict: bool,
}

// The part role depends on the manufacturer's data dictionary. These are
// L322 report labels, not universal names for every vehicle using UDS.
pub(crate) fn role(id: u16) -> Option<&'static str> {
    Some(match id {
        0xf111 | 0xf191 => "Hardware",
        0xf112 | 0xf113 => "Assembly",
        0xf122 | 0xf188 => "Software strategy",
        0xf124..=0xf126 => "Calibration",
        0xf108 | 0xf120 => "Signal configuration",
        _ => return None,
    })
}

fn printable(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().rposition(|b| !matches!(b, 0 | 32 | 255))? + 1;
    let token = &bytes[..end];
    if token.len() < 3
        || !token[0].is_ascii_alphanumeric()
        || !token.last()?.is_ascii_alphanumeric()
        || !token
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_'))
        || !token.iter().any(u8::is_ascii_digit)
        || token.iter().all(|b| *b == b'0')
    {
        return None;
    }
    Some(std::str::from_utf8(token).ok()?.into())
}

pub(super) fn decode(
    a: &mut Analysis,
    source: &str,
    time: f64,
    id: u16,
    bytes: &[u8],
) -> Option<String> {
    if !(1..=64).contains(&bytes.len()) || source.starts_with("K-line ") {
        return None;
    }
    let role = role(id)?;
    let value = printable(bytes);
    let hex = crate::gateway::hex(bytes);
    let msg = format!(
        "{role} candidate · {id:04X} · {}",
        value.as_deref().unwrap_or("raw bytes only")
    );
    a.module_parts.push(ModulePart {
        source: source.into(),
        time,
        identifier: format!("{id:04X}"),
        role: role.into(),
        value,
        hex,
        conflict: false,
    });
    Some(msg)
}

pub(super) fn mark_conflicts(a: &mut Analysis) {
    // Preserve every reply, including padding changes and repeated samples.
    // Key by bus and full CAN identifier, never by module name alone.
    let mut keys = BTreeMap::new();
    for p in &a.module_parts {
        let entry = keys
            .entry((&p.source, &p.identifier))
            .or_insert((&p.hex, false));
        entry.1 |= entry.0 != &p.hex;
    }
    let flags: Vec<_> = a
        .module_parts
        .iter()
        .map(|p| keys[&(&p.source, &p.identifier)].1)
        .collect();
    for (p, flag) in a.module_parts.iter_mut().zip(flags) {
        p.conflict = flag;
    }
}
