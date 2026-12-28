//! Passive only. BMW framing examples are documented in the I-bus report.
//! Neither endpoint is a confirmed diagnostic responder.
use super::{Analysis, Packet, ds2::octets};

// BMW examples and limitations in TECHNICAL.md. Keep the 12 AM / noon
// ambiguity even when one interpretation happens to match a nearby display.
#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct ClockInput {
    pub packet: u32,
    pub seconds: Option<f64>,
    pub entered: String,
    pub alternative: Option<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub pin8_request: Option<u32>,
    pub pin8_reply: Option<u32>,
    pub comparison_available: bool,
}

fn input(b: &[u8]) -> Option<(String, Option<String>)> {
    let &[0x3b, 6, 0x80, 0x40, 1, hour, minute @ 0..=59, _] = b else {
        return None;
    };
    let hour = match hour {
        0..=23 => hour,
        0x81..=0x8c => 12 + (hour - 0x80) % 12,
        _ => return None,
    };
    let other = (b[5] == 12).then(|| format!("00:{minute:02}"));
    Some((format!("{hour:02}:{minute:02}"), other))
}

fn display_time(b: &[u8]) -> Option<String> {
    let &[
        0x80,
        0x0c,
        0xe7,
        0x24,
        1,
        0,
        h,
        u @ b'0'..=b'9',
        b':',
        m @ b'0'..=b'5',
        v @ b'0'..=b'9',
        a,
        z,
        _,
    ] = b
    else {
        return None;
    };
    let tens = match h {
        b'0'..=b'2' => h - b'0',
        b' ' => 0,
        _ => return None,
    };
    let hour = 10 * tens + (u - b'0');
    let hour = match (a, z) {
        (b' ', b' ') if hour < 24 && h != b' ' => hour,
        (b'A' | b'P', b'M') if (1..=12).contains(&hour) => {
            hour % 12 + if a == b'P' { 12 } else { 0 }
        }
        _ => return None,
    };
    Some(format!("{hour:02}:{}{}", m as char, v as char))
}

// Stop at the first display or competing input, including a layout we
// cannot interpret. A later matching observation must never replace it.
fn nearby<'a>(packets: impl Iterator<Item = &'a Packet>, time: f64) -> Option<String> {
    for p in packets {
        let delta = (p.time - time).abs();
        if delta > 5.0 {
            break;
        }
        if !p.source.starts_with("I-bus ") {
            continue;
        }
        match p.bytes.as_slice() {
            [_, _, 0x80, 0x40, 1, ..] => break,
            [0x80, _, 0xe7, 0x24, 1, ..] => {
                return if delta > 0. {
                    display_time(&p.bytes)
                } else {
                    None
                };
            }
            _ => {}
        }
    }
    None
}

pub(super) fn compare(a: &mut Analysis, spans: &[(usize, usize)]) {
    // All timestamps must be known, in order, and from one observation
    // stream. Ordinary mixed CAN/serial logs cannot establish this.
    let clean = !a.truncated
        && a.damaged == 0
        && a.skipped == 0
        && a.sequence_gaps == 0
        && a.packets.iter().all(|p| {
            p.time >= 0.
                && (p.source.starts_with("I-bus ")
                    || (!spans.is_empty() && p.source.starts_with("DS2 ")))
        })
        && a.packets.windows(2).all(|p| p[0].time <= p[1].time);
    for (i, p) in a.packets.iter().enumerate() {
        if !p.source.starts_with("I-bus ") {
            continue;
        }
        let Some((entered, alternative)) = input(&p.bytes) else {
            continue;
        };
        a.clock_input_count += 1;
        if a.clock_inputs.len() == 20 {
            continue;
        }
        let mut row = ClockInput {
            packet: i as u32,
            seconds: (p.time >= 0.).then_some(p.time),
            entered,
            alternative,
            before: None,
            after: None,
            pin8_request: None,
            pin8_reply: None,
            comparison_available: clean,
        };
        if clean {
            row.before = nearby(a.packets[..i].iter().rev(), p.time);
            row.after = nearby(a.packets[i + 1..].iter(), p.time);
            if let Some(&(tx, rx)) = spans.iter().find(|&&(tx, rx)| {
                tx < i && i < rx && a.packets[tx].time < p.time && p.time < a.packets[rx].time
            }) {
                row.pin8_request = Some(tx as u32);
                row.pin8_reply = Some(rx as u32);
            }
        }
        a.clock_inputs.push(row);
    }
}

pub(super) fn line(line: &str, out: &mut Analysis) {
    let parse = || {
        let mut words = line.split_whitespace();
        let stamp = words.next()?.strip_prefix('(')?.strip_suffix(')')?;
        // Untimed input is never charted. The public packet ABI uses f64 seconds.
        let time = if stamp == "?" {
            -1.0
        } else {
            let value = stamp.parse::<f64>().ok()?;
            if !(0.0..1e11).contains(&value) {
                return None;
            }
            value
        };
        if words.next()? != "ibus" {
            return None;
        }
        let b = octets(words.next()?)?;
        if words.next().is_some()
            || b.len() < 5
            || b.len() != usize::from(b[1]) + 2
            || b.iter().fold(0, |x, b| x ^ b) != 0
        {
            return None;
        }
        Some((time, b))
    };
    let Some((time, bytes)) = parse() else {
        out.damaged += 1;
        return;
    };
    let source = format!("I-bus {:02X} → {:02X}", bytes[0], bytes[2]);
    let msg = if let Some(hhmm) = display_time(&bytes) {
        format!("BMW display time candidate · {hhmm}")
    } else if let Some((hhmm, other)) = input(&bytes) {
        let alternate = other.map(|t| format!(" or {t}")).unwrap_or_default();
        format!("BMW time input candidate · {hhmm}{alternate}")
    } else if matches!(bytes.as_slice(), [0xed | 0x3b, 5, 0x80, 0x41, 1, 1, _]) {
        "BMW time query candidate".into()
    } else {
        format!(
            "I-bus · command {:02X} · {} data bytes · unclassified",
            bytes[3],
            bytes.len() - 5
        )
    };
    let t = if time < 0. {
        "Untimed".into()
    } else {
        format!("{time:.6}")
    };
    out.events.push(format!("{t}  {source}  {msg}"));
    out.packets.push(Packet {
        source,
        time,
        bytes,
        description: Some(msg),
    });
}
