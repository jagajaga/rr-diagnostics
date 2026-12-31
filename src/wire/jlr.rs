//! Fixed read-only JLR identification routes. Source references in TECHNICAL.md.
//! A candidate responder address alone never proves module identity.
use super::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Bus {
    Hs11,
    Hs29,
    Ms11,
    Ms29,
}
impl Bus {
    pub(super) fn medium(self) -> bool {
        matches!(self, Self::Ms11 | Self::Ms29)
    }
    pub(super) fn extended(self) -> bool {
        matches!(self, Self::Ms29 | Self::Hs29)
    }
    pub(super) fn channel(self) -> u16 {
        if self.medium() { MS } else { CAN }
    }
    fn flags(self) -> u32 {
        if self.extended() { 0x100 } else { 0 }
    }
    pub(crate) fn address_list(self) -> String {
        self.targets()
            .iter()
            .map(|t| format!("{:X} → {:X}", t.0, t.1))
            .collect::<Vec<_>>()
            .join(", ")
    }
    fn targets(self) -> Vec<Target> {
        super::vin::SEARCH
            .iter()
            .filter(|r| r.bus == self)
            .map(|r| r.target)
            .collect()
    }
    pub(super) fn filter(self, target: Option<Target>) -> Vec<u8> {
        let mut bytes = vec![0; 4];
        bytes.extend((self.flags() as u16).to_le_bytes());
        bytes.extend([1, 4]);
        let (mask, id): (u32, u32) = match target {
            Some(Target(_, rx)) => (if self.extended() { 0x1fffffff } else { 0x7ff }, rx),
            None => (0, 0),
        };
        bytes.extend(mask.to_be_bytes());
        bytes.extend(id.to_be_bytes());
        bytes
    }
}
#[derive(Clone, Copy)]
pub(super) struct Target(pub(super) u32, pub(super) u32);
impl Target {
    pub(super) const fn fixed(addr: u8) -> Self {
        Self(0x18da00f1 | ((addr as u32) << 8), 0x18daf100 | addr as u32)
    }
}
#[derive(Default)]
pub(super) struct Inbox {
    pub(super) last_negative: Option<u8>,
    pub(super) timestamp: u32,
    pub(super) rx: Option<u32>,
    pub(super) frames: VecDeque<Vec<u8>>,
}
#[derive(Clone, Copy)]
pub(super) enum Read {
    Vin,
    SurveyVin2008,
    Faults,
    Part(u16),
    Measurement(u16, u16),
    Extended([u8; 4]),
    SnapshotIndex,
    Snapshot([u8; 3], u8),
}
impl Read {
    fn request(self) -> [u8; 8] {
        match self {
            Self::Part(id) | Self::Measurement(id, _) => {
                [3, 0x22, (id >> 8) as u8, id as u8, 0, 0, 0, 0]
            }
            Self::Extended([a, b, c, _]) => [6, 0x19, 6, a, b, c, 0xff, 0],
            Self::SnapshotIndex => [2, 0x19, 3, 0, 0, 0, 0, 0],
            Self::Snapshot([a, b, c], record) => [6, 0x19, 4, a, b, c, record, 0],
            Self::Vin | Self::SurveyVin2008 => [3, 0x22, 0xf1, 0x90, 0, 0, 0, 0],
            Self::Faults => [3, 0x19, 2, 0xaf, 0, 0, 0, 0],
        }
    }
    fn expected(self, data: &[u8], size: usize) -> bool {
        match self {
            Self::Part(id) => {
                (4..=67).contains(&size) && data.starts_with(&[0x62, (id >> 8) as u8, id as u8])
            }
            Self::Measurement(id, len) => {
                size == usize::from(len) + 3 && data.starts_with(&[0x62, (id >> 8) as u8, id as u8])
            }
            // The six bytes in a classic first frame already identify the
            // complete DTC and status. Check them before authorizing CTS.
            Self::Extended([a, b, c, status]) => {
                (6..=198).contains(&size) && data.starts_with(&[0x59, 6, a, b, c, status])
            }
            Self::SnapshotIndex => size >= 2 && (size - 2) % 4 == 0 && data.starts_with(&[0x59, 3]),
            Self::Snapshot([a, b, c], _) => size >= 11 && data.starts_with(&[0x59, 4, a, b, c]),
            Self::Vin | Self::SurveyVin2008 => size == 20 && data.starts_with(&[0x62, 0xf1, 0x90]),
            Self::Faults => size >= 3 && (size - 3) % 4 == 0 && data.starts_with(&[0x59, 2]),
        }
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn start_raw(&mut self, bus: Bus, listen: bool) -> Result<(), String> {
        let node = bus.channel();
        self.channel = Some(node);
        self.extended = bus.extended();
        let flags = bus.flags() | if listen { 0x10000000 } else { 0 };
        let rate: u32 = if bus.medium() { 125000 } else { 500000 };
        let mut payload = flags.to_le_bytes().to_vec();
        payload.extend(rate.to_le_bytes());
        self.command(node, 6, &payload)?;
        let mut pins = [0; 12];
        pins[0] = 1;
        (pins[4], pins[8]) = if bus.medium() { (3, 11) } else { (6, 14) };
        self.command(node, 0x12, &pins)?;
        writeln!(
            self.journal,
            "\n{bus:?} · {rate} bit/s · pins {}/{}",
            pins[4], pins[8]
        )
        .unwrap();
        self.discovering = !listen;
        Ok(())
    }
    pub(super) fn open_raw(&mut self, bus: Bus, listen: bool) -> Result<(), String> {
        self.start_raw(bus, listen)?;
        let node = bus.channel();
        if listen {
            self.add_filter(node, &bus.filter(None))?;
            return self.collect(4000);
        }
        let mut identity = None;
        for target in bus.targets() {
            self.power()?;
            self.add_filter(node, &bus.filter(Some(target)))?;
            self.inbox.rx = Some(target.1);
            let vin = self.read_module(bus, target, Read::Vin)?;
            if let Some(data) = vin {
                let v = std::str::from_utf8(&data[3..]).map_err(|_| "Invalid VIN bytes")?;
                let profile = crate::identify(v.to_owned()).filter(|_| {
                    v.bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                });
                if let Some(p) = profile {
                    if (p.year < 2010) != bus.extended() || p.year < 2005 {
                        return Err("VIN and address format disagree. Stopping.".into());
                    }
                    if identity.as_deref().is_some_and(|earlier| earlier != v) {
                        return Err("Different VINs on one bus. Stopping.".into());
                    }
                    identity = Some(v.to_owned());
                    writeln!(self.journal, "L322 candidate · {} {}", p.year, p.engine).unwrap();
                    self.power()?;
                    self.read_module(bus, target, Read::Faults)?;
                } else {
                    writeln!(self.journal, "Unknown vehicle. Fault read skipped.").unwrap();
                }
            }
            self.inbox.rx = None;
            self.remove_filter(node)?;
        }
        Ok(())
    }
    pub(super) fn remove_filter(&mut self, node: u16) -> Result<(), String> {
        let handle = self.filters.pop().ok_or("No active filter")?;
        let mut remove = vec![if node == ISO { 2 } else { 0 }, 0, 0, 0];
        remove.extend(handle.to_le_bytes());
        // Do not retry an uncertain removal. The handle may have been retired.
        self.command(node, 14, &remove)
            .map(|_| ())
            .map_err(|e| format!("Filter removal failed. Cleanup uncertain · {e}"))
    }
    // Called only for a fixed read or a single ISO-TP Continue To Send.
    fn tx(&mut self, bus: Bus, target: Target, read: Option<Read>) -> Result<(), String> {
        let frame = read
            .map(Read::request)
            .unwrap_or([0x30, 0, 0, 0, 0, 0, 0, 0]);
        let mut b = bus.flags().to_le_bytes().to_vec();
        b.extend(1000u32.to_le_bytes());
        b.extend(12u32.to_le_bytes());
        b.extend(target.0.to_be_bytes());
        b.extend(frame);
        writeln!(
            self.journal,
            "{:X} → {:X}  {frame:02X?}",
            target.0, target.1
        )
        .unwrap();
        self.command(bus.channel(), 8, &b)?;
        let until = Instant::now() + Duration::from_millis(1100);
        while self.tx != Transmission::Confirmed {
            let frame = self.next(until)?.ok_or("CAN transmission unconfirmed")?;
            self.ingest(&frame)?;
        }
        Ok(())
    }
    pub(super) fn read_module(
        &mut self,
        bus: Bus,
        target: Target,
        read: Read,
    ) -> Result<Option<Vec<u8>>, String> {
        // Quick surveys and full inspections must use the same boundaries.
        // A second reply must never be discarded to start another request.
        if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
            return Err("Unexpected data before module request".into());
        }
        self.inbox.last_negative = None;
        let reply = self.module_exchange(bus, target, read)?;
        self.collect(50)?;
        if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
            return Err("Unexpected additional response or incomplete adapter data".into());
        }
        Ok(reply)
    }

    fn module_exchange(
        &mut self,
        bus: Bus,
        target: Target,
        read: Read,
    ) -> Result<Option<Vec<u8>>, String> {
        self.tx(bus, target, Some(read))?;
        let mut deadline = Instant::now() + Duration::from_millis(1100);
        let mut payload = Vec::new();
        let mut total = 0;
        let mut seq = 1;
        let mut pending = false;
        loop {
            let Some(frame) = self.inbox.frames.pop_front() else {
                if let Some(b) = self.next(deadline)? {
                    self.ingest(&b)?;
                    continue;
                }
                if total != 0 || pending {
                    return Err("Incomplete ISO-TP or pending reply".into());
                }
                writeln!(self.journal, "No response in window").unwrap();
                return Ok(None);
            };
            let pci = frame[0];
            match pci >> 4 {
                0 if total == 0 && pci != 0 && frame.len() > pci as usize => {
                    let bytes = &frame[1..=pci as usize];
                    if let [0x7f, sid, nrc] = bytes
                        && *sid == read.request()[1]
                    {
                        writeln!(self.journal, "Negative response {nrc:02X}").unwrap();
                        if *nrc == 0x78 {
                            if !pending {
                                deadline = Instant::now() + Duration::from_secs(5);
                                pending = true;
                            }
                            continue;
                        }
                        self.inbox.last_negative = Some(*nrc);
                        return Ok(None);
                    }
                    if !read.expected(bytes, bytes.len()) {
                        return Err("Unexpected single-frame reply".into());
                    }
                    payload.extend(bytes);
                    break;
                }
                1 if total == 0 && frame.len() == 8 => {
                    total = (pci as usize & 15) * 256 + frame[1] as usize;
                    let padded = matches!(read, Read::Vin | Read::SurveyVin2008)
                        && total == 27
                        && (frame[2..] == [0x62, 0xf1, 0x90, b'S', b'A', b'L']
                            || (matches!(read, Read::SurveyVin2008)
                                && bus == Bus::Hs29
                                && target.1 == 0x18daf119
                                && frame[2..] == [0x62, 0xf1, 0x90, 32, 32, 32]))
                        && bus.extended()
                        && (matches!(read, Read::SurveyVin2008)
                            && super::survey::plan(2008)
                                .iter()
                                .any(|r| r.bus == bus && r.target.1 == target.1)
                            || crate::capture::padded_vin_source(&format!(
                                "{} {:X}",
                                if bus.medium() { "ms0" } else { "hs0" },
                                target.1
                            )));
                    if total < 8 || !(read.expected(&frame[2..], total) || padded) {
                        return Err("Unexpected first frame. Flow control withheld.".into());
                    }
                    payload.extend(&frame[2..]);
                    self.tx(bus, target, None)?;
                    deadline = Instant::now() + Duration::from_secs(2);
                }
                2 if total > 0 && pci & 15 == seq => {
                    let take = (total - payload.len()).min(7);
                    if frame.len() <= take {
                        return Err("Short consecutive frame".into());
                    }
                    payload.extend(&frame[1..=take]);
                    if payload.len() == total {
                        break;
                    }
                    seq = (seq + 1) & 15;
                }
                _ => return Err("Unexpected ISO-TP sequence".into()),
            }
        }
        if matches!(read, Read::Vin | Read::SurveyVin2008) && payload.len() == 27 {
            if matches!(read, Read::SurveyVin2008)
                && bus == Bus::Hs29
                && target.1 == 0x18daf170
                && crate::capture::partial_lighting_vin(&payload)
            {
                return Ok(Some(payload));
            }
            if matches!(read, Read::SurveyVin2008)
                && bus == Bus::Hs29
                && target.1 == 0x18daf119
                && crate::capture::blank_transfer_vin(&payload)
            {
                return Ok(Some(payload));
            }
            if !crate::capture::valid_padded_vin(&payload) {
                return Err("Invalid padded F190 response".into());
            }
            // Only the reassembled result is normalized. Link::ingest has
            // already kept all four original frames in the capture.
            payload.truncate(20);
        }
        if matches!(read, Read::Faults) {
            writeln!(
                self.journal,
                "{} UDS records · status availability {:02X}",
                (payload.len() - 3) / 4,
                payload[2]
            )
            .unwrap();
        }
        Ok(Some(payload))
    }
}
