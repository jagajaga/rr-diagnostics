//! Offline USBPcap file reader. Never opens a device or passes a USB command
//! through to the driver. See docs/usb-traces.md for the accepted subset.
mod records;
use crate::gateway::hex;
use crate::wire::{BoardIdentity, ds2_order_valid};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, uniffi::Record)]
pub struct UsbTraceReview {
    pub summary: String,
    pub ds2: bool,
    pub can_log: Option<String>,
    pub responses: bool,
    pub review: Option<String>,
    pub reference: Option<String>,
}

type Checked<T> = Result<T, &'static str>;
const FILE: &str = "Expected a complete USBPcap .pcap or .pcapng file, up to 32 MiB.";
const USB: &str = "Incomplete, ambiguous or unsuccessful USB transfer.";
const FRAME: &str = "Invalid or incomplete Mongoose message.";
const ORDER: &str = "Mongoose request, reply or channel order does not match.";
const SERIAL: &str =
    "Expected one 9600 baud pin 8 session with even parity and confirmed DS2 reads.";
const MAX_FILE: usize = 32 * 1024 * 1024;
const LINE: u16 = 0x0301;
const DEVICE: u16 = 1;

// Callers check each fixed header and payload size before indexing.
fn word(x: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([x[i], x[i + 1]])
}
fn long(x: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(x[i..i + 4].try_into().unwrap())
}

// Pair submit and completion by IRP, including the empty side. Time on
// OUT is the submit time. Time on IN is the host completion time.
fn decode(file: &[u8]) -> Checked<Trace> {
    let mut records = records::Records::open(file)?;
    let mut trace = Trace::default();
    let mut outstanding = BTreeMap::new();
    let mut pending = Vec::new();
    let mut direction = 0;
    let mut start = 0;
    let mut terminal = false;
    while let Some((t, r)) = records.next()? {
        let h = usize::from(word(r, 0));
        if h < 27 || h > r.len() || long(r, 23) as usize != r.len() - h {
            return Err(USB);
        }
        let ep = r[21];
        if !matches!(ep, 1 | 0x82) {
            continue;
        }
        if terminal || h != 27 || word(r, 14) != 9 || r[22] != 3 || r[16] > 1 {
            return Err(USB);
        }
        let key = (word(r, 17), word(r, 19));
        if *trace.device.get_or_insert(key) != key {
            return Err("Multiple USB addresses. Use a capture of one adapter.");
        }
        let irp = u64::from_le_bytes(r[2..10].try_into().unwrap());
        let complete = r[16] == 1;
        if complete {
            if outstanding.remove(&irp) != Some(ep) {
                return Err(USB);
            }
        } else if outstanding.len() >= 1024 || outstanding.insert(irp, ep).is_some() {
            return Err(USB);
        }
        let data = &r[h..];
        let status = long(r, 10);
        if status != 0 {
            // Some Windows captures cancel the last outstanding empty
            // read after a successful device close. Never ignore it mid-run.
            if status == 0xc0010000 && trace.closed && ep == 0x82 && complete && data.is_empty() {
                terminal = true;
                continue;
            }
            return Err(USB);
        }
        if (ep == 0x82) != complete {
            if !data.is_empty() {
                return Err(USB);
            }
            continue;
        }
        if data.is_empty() {
            continue;
        }
        if !pending.is_empty() && ep != direction {
            return Err(FRAME);
        }
        direction = ep;
        let mut data = data;
        while !data.is_empty() {
            if pending.is_empty() {
                start = t;
            }
            if pending.len() < 4 {
                let n = data.len().min(4 - pending.len());
                pending.extend_from_slice(&data[..n]);
                data = &data[n..];
                if pending.len() < 4 {
                    break;
                }
            }
            let n = word(&pending, 0);
            if !(12..=6144).contains(&n) || n ^ 0x51e6 != word(&pending, 2) {
                return Err(FRAME);
            }
            let size = usize::from(n) + 4;
            let take = (size - pending.len()).min(data.len());
            pending.extend_from_slice(&data[..take]);
            data = &data[take..];
            if pending.len() == size {
                trace.message(ep, &pending[4..], start, t)?;
                pending.clear();
            }
        }
    }
    if !outstanding.is_empty()
        || !pending.is_empty()
        || trace.request.is_some()
        || !(trace.closed || trace.board_only())
    {
        return Err("Missing USB completion, adapter reply or device close.");
    }
    Ok(trace)
}

struct Command {
    node: u16,
    op: u16,
    seq: u16,
    data: Vec<u8>,
    time: u64,
}

#[derive(Default)]
struct SerialRead {
    request: Vec<u8>,
    received: Vec<u8>,
    early: usize,
    seq: u16,
    confirmed: bool,
    time: u64,
}

// Only single-channel RX is preserved. No request, status, other USB
// traffic or synthetic timing enters a log. The source name distinguishes
// these imported recordings from the driver's hs0/ms0 follow-up routes.
struct CanLog {
    count: u32,
    rows: String,
    last: u32,
    iso: bool,
    medium: bool,
    extended: bool,
    configured: bool,
}
impl CanLog {
    fn new(node: u16, d: &[u8]) -> Checked<Self> {
        let flags = long(d, 0);
        let rate = if node == 0x1501 { 125000 } else { 500000 };
        if flags & !0x10000100 != 0 || long(d, 4) != rate {
            return Err("Unrecognized CAN rate or flags.");
        }
        Ok(Self {
            count: 0,
            rows: String::new(),
            last: 0,
            iso: node == 0x0601,
            medium: node == 0x1501,
            extended: flags & 0x100 != 0,
            configured: false,
        })
    }
    fn pins(&mut self, node: u16, d: &[u8]) -> Checked<()> {
        let pair = if node == 0x1501 { (3, 11) } else { (6, 14) };
        if self.configured || d.len() != 12 || long(d, 0) != 1 || (long(d, 4), long(d, 8)) != pair {
            return Err("Unexpected CAN pin selection.");
        }
        self.configured = true;
        Ok(())
    }
    fn receive(&mut self, node: u16, b: &[u8]) -> Checked<()> {
        if !self.configured {
            return Err("CAN traffic before confirmed pin selection.");
        }
        if word(b, 4) == 10 {
            return if matches!(long(b, 12), 0x106 | 0x108 | 0x10e) {
                Ok(())
            } else {
                Err("Unexpected CAN status or transport error.")
            };
        }
        let time = long(b, 16);
        if !(29..=36).contains(&b.len())
            || usize::from(word(b, 20)) != b.len() - 24
            || word(b, 22) != word(b, 20)
            || long(b, 12) != if self.extended { 0x100 } else { 0 }
            || self.count >= 50000
            || time < self.last
        {
            return Err("Invalid CAN frame, timestamp or recording length.");
        }
        let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
        if id > if self.extended { 0x1fffffff } else { 0x7ff } {
            return Err("CAN identifier does not fit the selected width.");
        }
        let width = if self.extended { 8 } else { 3 };
        let source = if node == 0x1501 { "usbMS" } else { "usbHS" };
        writeln!(
            self.rows,
            "({}.{:06}) {source} {id:0width$X}#{}",
            time / 1000000,
            time % 1000000,
            hex(&b[28..])
        )
        .unwrap();
        self.last = time;
        self.count += 1;
        Ok(())
    }
}

#[derive(Default)]
struct Trace {
    device: Option<(u16, u16)>,
    request: Option<Command>,
    commands: u32,
    seq: u16,
    board: Option<BoardIdentity>,
    version_stage: u8,
    supply: Option<(u32, u32, u32)>,
    opened: bool,
    checked: bool,
    closed: bool,
    channel: Option<u16>,
    channels: u32,
    can: Option<CanLog>,
    serial_stage: u8,
    serial: Option<SerialRead>,
    reads: u8,
    rows: String,
    epoch: u64,
}

impl Trace {
    // Identification with or without a preceding echo can be the entire
    // recorded exchange. This never satisfies the closed-session export gate.
    fn board_only(&self) -> bool {
        self.board.is_some() && self.commands <= 2 && !self.opened
    }

    fn message(&mut self, ep: u8, b: &[u8], start: u64, end: u64) -> Checked<()> {
        if self.closed {
            return Err(ORDER);
        }
        let op = word(b, 4);
        let seq = word(b, 6);
        if ep == 1 {
            self.finish_read()?;
            if self.request.is_some()
                || word(b, 2) != 0
                || op & 0x8000 != 0
                || seq != self.seq % 255 + 1
                || word(b, 8) != u16::from(op == 8)
            {
                return Err(ORDER);
            }
            self.seq = seq;
            self.commands += 1;
            let node = word(b, 0);
            if self.commands == 1 && !matches!((node, op), (DEVICE, 0x100 | 0x109)) {
                return Err("Missing initial Mongoose echo or board query.");
            }
            if self.commands == 2 && (self.board.is_some() || (node, op) != (DEVICE, 0x109)) {
                return Err("Missing initial board information.");
            }
            self.request = Some(Command {
                node,
                op,
                seq,
                data: b[12..].to_vec(),
                time: start,
            });
            return Ok(());
        }
        if word(b, 0) != 0 {
            return Err(ORDER);
        }
        if op & 0x8000 == 0 {
            return self.indication(b, end);
        }
        let cmd = self.request.take().ok_or(ORDER)?;
        if (word(b, 2), op, seq) != (cmd.node, cmd.op | 0x8000, cmd.seq) {
            return Err(ORDER);
        }
        if cmd.op == 0x100 {
            return if self.commands == 1 && b.len() == 12 && cmd.data.is_empty() {
                Ok(())
            } else {
                Err(ORDER)
            };
        }
        if b.len() < 20 {
            return Err(FRAME);
        }
        let status = long(b, 12);
        if status != 0
            && !(cmd.op == 8 && status == 0x100)
            && !(cmd.op == 0x103
                && status == 7
                && b[20..].starts_with(b"Board already in firmware\0"))
        {
            return Err("Adapter returned an error status.");
        }
        self.reply(cmd, b)
    }

    fn reply(&mut self, cmd: Command, b: &[u8]) -> Checked<()> {
        let d = cmd.data.as_slice();
        // The recorded B2 version sequence is standalone and cannot
        // supply a vehicle log or DS2 reference. Never expose serial bytes.
        if self.version_stage != 0
            || (cmd.node == DEVICE && cmd.op == 12 && d == 43u32.to_le_bytes())
        {
            let board = self.board.ok_or(ORDER)?;
            let value = |id: u32, expected: u32| {
                d == id.to_le_bytes()
                    && b.len() == 28
                    && long(b, 20) == id
                    && long(b, 24) == expected
            };
            match (self.version_stage, cmd.node, cmd.op) {
                (0, DEVICE, 12)
                    if self.checked
                        && self.channels == 0
                        && self.supply.is_none()
                        && value(43, board.firmware) =>
                {
                    self.version_stage = 1
                }
                (1, DEVICE, 12) if value(42, board.bootloader) => self.version_stage = 2,
                (2, DEVICE, 0x13)
                    if d == [0; 4]
                        && b.len() == 41
                        && long(b, 20) == 0
                        && b[40] == 0
                        && b[24..40].iter().all(u8::is_ascii_graphic) =>
                {
                    self.version_stage = 3
                }
                (3, DEVICE, 5) if d.is_empty() => self.closed = true,
                _ => return Err(ORDER),
            }
            return Ok(());
        }
        match (cmd.node, cmd.op) {
            (DEVICE, 0x109) if d.is_empty() && b.len() == 180 && self.channel.is_none() => {
                let info = BoardIdentity::parse(b).ok_or(FRAME)?;
                if let Some(initial) = self.board {
                    if !matches!(initial.state, 1 | 2) {
                        return Err("Unrecognized initial board status.");
                    }
                    if info.kind != initial.kind
                        || info.firmware != initial.firmware
                        || info.bootloader != initial.bootloader
                        || !self.opened
                        || self.checked
                    {
                        return Err("Board identity changed or was repeated unexpectedly.");
                    }
                    self.checked = true;
                }
                self.board = Some(info);
            }
            (DEVICE, 0x111 | 0x103) if !self.opened && d.is_empty() => {}
            (DEVICE, 12) if d == 47u32.to_le_bytes() && !self.opened => {}
            (DEVICE, 12) if d == 3u32.to_le_bytes() && self.opened => {
                if b.len() != 28 || long(b, 20) != 3 || !(9000..36264).contains(&long(b, 24)) {
                    return Err("Missing or off-scale connector indication.");
                }
                let mv = long(b, 24);
                let (count, min, max) = self.supply.unwrap_or((0, mv, mv));
                self.supply = Some((count + 1, min.min(mv), max.max(mv)));
            }
            (DEVICE, 3) if !self.opened && d.is_empty() => self.opened = true,
            (DEVICE, 5)
                if self.opened && self.checked && self.channel.is_none() && d.is_empty() =>
            {
                self.closed = true
            }
            (LINE | 0x0501 | 0x0601 | 0x1501, 6)
                if self.checked && self.channel.is_none() && d.len() == 8 =>
            {
                if self.serial_stage != 0 {
                    return Err(SERIAL);
                }
                if cmd.node == LINE {
                    if self.channels != 0 || d != [0, 0, 0, 0, 0x80, 0x25, 0, 0] {
                        return Err(SERIAL);
                    }
                    self.serial_stage = 1;
                } else {
                    if self.channels != 0 {
                        return Err("Use a single CAN channel per capture.");
                    }
                    self.can = Some(CanLog::new(cmd.node, d)?);
                }
                self.channels += 1;
                self.channel = Some(cmd.node);
            }
            (node, 7) if self.channel == Some(node) && d.is_empty() => {
                if node == LINE && (self.serial_stage != 3 || self.reads == 0) {
                    return Err(SERIAL);
                }
                self.channel = None;
            }
            (LINE, 0x12)
                if self.channel == Some(LINE)
                    && self.serial_stage == 1
                    && d == [1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0] =>
            {
                self.serial_stage = 2
            }
            (LINE, 0x10)
                if self.channel == Some(LINE)
                    && self.serial_stage == 2
                    && d == [1, 0, 0, 0, 0x16, 0, 0, 0, 2, 0, 0, 0] =>
            {
                self.serial_stage = 3
            }
            (LINE, 8) if self.channel == Some(LINE) && self.serial_stage == 3 => {
                if self.reads >= 18
                    || !(16..=17).contains(&d.len())
                    || d[..8] != [0; 8]
                    || long(d, 8) as usize != d.len() - 12
                {
                    return Err(SERIAL);
                }
                let data = &d[12..];
                if !crate::capture::ds2::valid(data)
                    || !matches!(&data[2..data.len() - 1], [0] | [4] | [4, _])
                {
                    return Err(SERIAL);
                }
                if self.reads == 0 {
                    self.epoch = cmd.time;
                }
                self.reads += 1;
                Self::row(&mut self.rows, cmd.time - self.epoch, "tx", data)?;
                self.serial = Some(SerialRead {
                    request: data.to_vec(),
                    seq: cmd.seq,
                    time: cmd.time,
                    ..Default::default()
                });
            }
            (LINE, _) => return Err(SERIAL),
            (node, 0x12) if self.channel == Some(node) => {
                self.can.as_mut().ok_or(ORDER)?.pins(node, d)?
            }
            (node, 8 | 0xd | 0xe) if self.channel == Some(node) => {}
            _ => return Err(ORDER),
        }
        Ok(())
    }

    fn row(rows: &mut String, nanos: u64, dir: &str, bytes: &[u8]) -> Checked<()> {
        writeln!(
            rows,
            "{}",
            serde_json::json!({"t":nanos as f64/1e9,"dir":dir,"data":hex(bytes)})
        )
        .unwrap();
        if rows.len() > 65536 {
            return Err("Serial recording too large.");
        }
        Ok(())
    }

    fn indication(&mut self, b: &[u8], t: u64) -> Checked<()> {
        let node = word(b, 2);
        if self.channel != Some(node) || b.len() < 20 || !matches!(word(b, 4), 9 | 10) {
            return Err(ORDER);
        }
        if node != LINE {
            return self.can.as_mut().ok_or(ORDER)?.receive(node, b);
        }
        let read = self.serial.as_mut().ok_or(SERIAL)?;
        if t - read.time > 5_000_000_000 {
            return Err(SERIAL);
        }
        match word(b, 4) {
            10 if long(b, 12) == 0x106 && word(b, 6) == read.seq && !read.confirmed => {
                read.confirmed = true
            }
            10 if long(b, 12) == 0x108 => {}
            9 if b.len() >= 25 && long(b, 12) == 0 && usize::from(word(b, 20)) == b.len() - 24 => {
                let data = &b[24..];
                if read.received.len() + data.len() > 260 {
                    return Err(SERIAL);
                }
                read.received.extend_from_slice(data);
                if !read.confirmed {
                    read.early = read.received.len();
                }
                Self::row(&mut self.rows, t - self.epoch, "rx", data)?;
            }
            _ => return Err(SERIAL),
        }
        Ok(())
    }

    fn finish_read(&mut self) -> Checked<()> {
        let Some(read) = self.serial.take() else {
            return Ok(());
        };
        if !read.confirmed || !ds2_order_valid(&read.request, &read.received, read.early) {
            return Err("Unconfirmed transmission or early serial reply.");
        }
        let r = read
            .received
            .strip_prefix(read.request.as_slice())
            .unwrap_or(&read.received);
        if !crate::capture::ds2::valid(r) || r[0] != read.request[0] || r[2] != 0xa0 {
            return Err("Missing, malformed or refused DS2 reply.");
        }
        Ok(())
    }

    fn review(self, module: String, vin: String) -> Checked<UsbTraceReview> {
        let (bus, device) = self.device.ok_or(FILE)?;
        let board = self.board.ok_or(ORDER)?;
        let matched = self.closed && board.reference_match() && board.state == 1;
        let ds2 = matched && self.reads > 0;
        let mut summary = format!(
            "USB bus {bus} · device {device} · {} {}\n{}\n",
            self.commands,
            if self.commands == 1 {
                "command with reply"
            } else {
                "commands with replies"
            },
            board.summary()
        );
        if self.version_stage == 3 {
            summary.push_str("Both version queries match the board reply. Serial withheld.\n");
        }
        if let Some((n, min, max)) = self.supply {
            writeln!(summary,"Connector indications · samples {n} · min {min} mV · max {max} mV · unverified adapter readings").unwrap();
        }
        if self.board_only() {
            summary.push_str(
                "Board query only. No device session or vehicle traffic verified. No export.",
            );
        } else if !matched {
            summary.push_str("Board status, firmware or bootloader differs from the active reference. No export.");
        } else if ds2 {
            let plural = if self.reads == 1 { "" } else { "s" };
            write!(summary,"Pin 8 requested · 9600 baud · even parity requested\n{} confirmed serial exchange{plural} · module and vehicle unverified",self.reads).unwrap();
        } else if let Some(can) = &self.can {
            let bus = if can.medium {
                "MS-CAN · 125 kbit/s"
            } else {
                "HS-CAN · 500 kbit/s"
            };
            let width = if can.extended { 29 } else { 11 };
            let plural = if can.count == 1 { "" } else { "s" };
            write!(
                summary,
                "{bus} · {width}-bit · {} received frame{plural}",
                can.count
            )
            .unwrap();
        } else {
            summary.push_str("No vehicle channel opened.");
        }
        let responses = matched && self.can.as_ref().is_some_and(|can| can.iso);
        let can_log = self
            .can
            .filter(|can| matched && can.count > 0)
            .map(|can| can.rows);
        let mut output = UsbTraceReview {
            can_log,
            responses,
            summary,
            ds2,
            reference: None,
            review: None,
        };
        if !ds2 || (module.is_empty() && vin.is_empty()) {
            return Ok(output);
        }
        if module.len() > 4 || vin.len() != 17 || !vin.is_ascii() {
            output.summary = "No reference · check the module and full VIN.".into();
            return Ok(output);
        }
        let log = format!(
            "{}\n{}",
            serde_json::json!({"event":"session","version":1,"pin":8,"protocol":"DS2","module":module,"origin":"reference","vin":vin}),
            self.rows
        );
        let review = crate::identify(vin.clone())
            .filter(|_| vin.len() == 17 && vin == vin.to_ascii_uppercase() && log.len() <= 65536)
            .and_then(|profile| match module.as_str() {
                "PAM" => crate::gateway_review(log.clone(), profile.year, profile.engine),
                "AHCM" => crate::heater_review(log.clone(), profile.year, profile.engine),
                "BPM" | "HVAC" | "LCM" | "SCLM" | "RAIN" => {
                    crate::body_review(log.clone(), profile.year, profile.engine)
                }
                _ => None,
            });
        if let Some(text) = review {
            output.review = Some(text);
            output.reference = Some(log);
        } else {
            output.summary="No reference · check the VIN, module and complete identification and fault sequence.".into();
        }
        Ok(output)
    }
}

#[uniffi::export]
pub fn inspect_usb_trace(bytes: Vec<u8>, module: String, vin: String) -> UsbTraceReview {
    let result = decode(&bytes).and_then(|trace| trace.review(module, vin));
    result.unwrap_or_else(|e| UsbTraceReview {
        summary: format!("Cannot use this capture. {e}"),
        can_log: None,
        responses: false,
        ds2: false,
        reference: None,
        review: None,
    })
}
