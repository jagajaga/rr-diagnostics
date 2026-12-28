//! Passive only. BMW framing examples are documented in the I-bus report.
//! Neither endpoint is a confirmed diagnostic responder.
use super::{Analysis, Packet, ds2::octets};

fn display_time(b: &[u8]) -> Option<&str> {
    let [
        0x80,
        0x0c,
        0xe7,
        0x24,
        1,
        0,
        _,
        _,
        b':',
        _,
        _,
        b' ',
        b' ',
        _,
    ] = b
    else {
        return None;
    };
    let text = std::str::from_utf8(&b[6..11]).ok()?;
    if !text
        .bytes()
        .enumerate()
        .all(|(i, c)| i == 2 || c.is_ascii_digit())
        || text[..2].parse::<u8>().ok()? > 23
        || text[3..].parse::<u8>().ok()? > 59
    {
        return None;
    }
    Some(text)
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
