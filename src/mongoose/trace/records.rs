//! Single-interface USBPcap containers. Keep timestamps in nanoseconds until
//! the DS2 export so a reversal or a late reply cannot round into a valid read.
use super::{Checked, FILE, MAX_FILE, long, word};

const SECTION: u32 = 0x0a0d0d0a;
const INTERFACE: u32 = 1;
const STATS: u32 = 5;
const PACKET: u32 = 6;
const FORMAT: &str = "Use one little-endian pcapng 1.0 section and one USBPcap interface.";
const LOSS: &str = "The recording reports lost or damaged packets. No export.";
const NS: u64 = 1_000_000_000;

pub(super) struct Records<'a> {
    rest: &'a [u8],
    ng: bool,
    snap: usize,
    scale: u64,
    clock: u64,
    remaining: usize,
}

fn block<'a>(input: &mut &'a [u8]) -> Checked<(u32, &'a [u8])> {
    if input.len() < 12 {
        return Err(FILE);
    }
    let size = long(input, 4) as usize;
    if size < 12 || size % 4 != 0 || size > input.len() || long(input, size - 4) as usize != size {
        return Err(FILE);
    }
    let (b, rest) = input.split_at(size);
    *input = rest;
    Ok((long(b, 0), &b[8..size - 4]))
}

fn padded(data: &[u8], size: usize) -> Checked<(&[u8], &[u8])> {
    if size > data.len() {
        return Err(FILE);
    }
    let end = size.next_multiple_of(4);
    let rest = data.get(end..).ok_or(FILE)?;
    if data[size..end].iter().any(|&v| v != 0) {
        return Err(FILE);
    }
    Ok((&data[..size], rest))
}

// Inspect only options that affect interpretation or evidence of packet
// loss. Interface names, comments and other metadata never leave the reader.
fn options(kind: u32, mut data: &[u8]) -> Checked<Option<u64>> {
    let mut scale = None;
    while !data.is_empty() {
        if data.len() < 4 {
            return Err(FILE);
        }
        let code = word(data, 0);
        let (value, rest) = padded(&data[4..], word(data, 2) as usize)?;
        data = rest;
        match (kind, code) {
            (_, 0) if !data.is_empty() || !value.is_empty() => return Err(FILE),
            (INTERFACE, 9) => {
                scale = Some(match (scale, value) {
                    (None, [6]) => 1000,
                    (None, [9]) => 1,
                    _ => return Err("Use microsecond or nanosecond USB timestamps."),
                });
            }
            // One interface, relative times only. No FCS is defined for USBPcap.
            (INTERFACE, 13) if value != [0] => return Err(FORMAT),
            (INTERFACE, 14) if value.len() != 8 => return Err(FILE),
            (PACKET, 2) if value.len() != 4 || long(value, 0) & 0xffff_01e0 != 0 => {
                return Err(LOSS);
            }
            (PACKET, 4) | (STATS, 5 | 7) if value != [0; 8] => return Err(LOSS),
            _ => {}
        }
    }
    Ok(scale)
}

impl<'a> Records<'a> {
    pub(super) fn open(mut file: &'a [u8]) -> Checked<Self> {
        if !(24..=MAX_FILE).contains(&file.len()) {
            return Err(FILE);
        }
        let ng = long(file, 0) == SECTION;
        let (snap, scale) = if ng {
            let (_, header) = block(&mut file)?;
            if header.len() < 16 || long(header, 0) != 0x1a2b3c4d || long(header, 4) != 1 {
                return Err(FORMAT);
            }
            let size = u64::from_le_bytes(header[8..16].try_into().unwrap());
            if size != u64::MAX && size != file.len() as u64 {
                return Err(FILE);
            }
            options(SECTION, &header[16..])?;
            let (kind, idb) = block(&mut file)?;
            if kind != INTERFACE || idb.len() < 8 || long(idb, 0) != 249 {
                return Err(FORMAT);
            }
            let snap = long(idb, 4) as usize;
            (
                if snap == 0 { MAX_FILE } else { snap },
                options(INTERFACE, &idb[8..])?.unwrap_or(1000),
            )
        } else {
            if long(file, 4) != 0x00040002 || long(file, 20) != 249 {
                return Err(FILE);
            }
            let scale = match long(file, 0) {
                0xa1b2c3d4 => 1000,
                0xa1b23c4d => 1,
                _ => return Err(FILE),
            };
            let snap = long(file, 16) as usize;
            file = &file[24..];
            (snap, scale)
        };
        Ok(Self {
            rest: file,
            ng,
            snap,
            scale,
            clock: 0,
            remaining: 500_000,
        })
    }

    pub(super) fn next(&mut self) -> Checked<Option<(u64, &'a [u8])>> {
        while !self.rest.is_empty() {
            self.remaining = self.remaining.checked_sub(1).ok_or(FILE)?;
            let (time, packet) = if self.ng {
                let (kind, body) = block(&mut self.rest)?;
                if kind == STATS && body.len() >= 12 && long(body, 0) == 0 {
                    options(STATS, &body[12..])?;
                    continue;
                }
                if kind != PACKET || body.len() < 20 || long(body, 0) != 0 {
                    return Err(FORMAT);
                }
                // High word first, with each word in section byte order.
                let ticks = (u64::from(long(body, 4)) << 32) | u64::from(long(body, 8));
                let size = long(body, 12);
                if size != long(body, 16) {
                    return Err(FILE);
                }
                let (packet, opts) = padded(&body[20..], size as usize)?;
                options(PACKET, opts)?;
                (ticks.checked_mul(self.scale).ok_or(FILE)?, packet)
            } else {
                let b = self.rest;
                if b.len() < 16 {
                    return Err(FILE);
                }
                let size = long(b, 8) as usize;
                let fraction = u64::from(long(b, 4)) * self.scale;
                if fraction >= NS || size != long(b, 12) as usize || size > b.len() - 16 {
                    return Err(FILE);
                }
                self.rest = &b[16 + size..];
                (u64::from(long(b, 0)) * NS + fraction, &b[16..16 + size])
            };
            if time < self.clock || !(27..=self.snap).contains(&packet.len()) {
                return Err(FILE);
            }
            self.clock = time;
            return Ok(Some((time, packet)));
        }
        Ok(None)
    }
}
