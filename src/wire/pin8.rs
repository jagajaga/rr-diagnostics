//! LM 2007–09, cluster diagnostic port. The ISO 9141 line carries DS2,
//! never arbitrary I-bus frames. See TECHNICAL.md for the evidence limits.
use super::*;
use crate::gateway::{Reference, hex, reads, response};

pub(super) const LINE: u16 = 0x0301;
#[derive(Default)]
pub(super) struct Line {
    pub start: Option<Instant>,
    bytes: Vec<u8>,
}
impl<T: Pipe> Link<'_, T> {
    pub(super) fn receive_line(&mut self, b: &[u8]) -> Result<(), String> {
        let start = self
            .line
            .start
            .ok_or("Unexpected serial data outside a read")?;
        if b.len() < 25
            || long(b, 12) != 0
            || word(b, 20) as usize != b.len() - 24
            || self.line.bytes.len() + b.len() - 24 > 260
        {
            return Err("Unrecognized serial record or receive status".into());
        }
        self.line.bytes.extend(&b[24..]);
        self.count += 1;
        writeln!(
            self.log,
            "{}",
            serde_json::json!({"t":start.elapsed().as_secs_f64(),"dir":"rx","data":hex(&b[24..])})
        )
        .unwrap();
        Ok(())
    }
    pub(super) fn select_pin8(&mut self) -> Result<(), String> {
        self.channel = Some(LINE);
        self.command(LINE, 6, &[0, 0, 0, 0, 0x80, 0x25, 0, 0])?;
        self.command(LINE, 0x12, &[1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0])?;
        self.command(LINE, 0x10, &[1, 0, 0, 0, 0x16, 0, 0, 0, 2, 0, 0, 0])?;
        writeln!(self.journal,"\nPin 8 selection and 9600 8E1 request acknowledged. Parity and electrical routing unverified.").unwrap();
        Ok(())
    }
    pub(super) fn parking(&mut self, r: Reference) -> Result<(), String> {
        self.select_pin8()?;
        let start = Instant::now();
        for (idx, req) in reads(r.node).iter().enumerate() {
            self.power()?;
            if !self.rx.is_empty() {
                return Err("Trailing adapter data before DS2 request".into());
            }
            let mut payload = vec![0u8; 12];
            payload[8] = req.len() as u8;
            payload.extend(req);
            self.line = Line {
                start: Some(start),
                bytes: vec![],
            };
            self.tx_done = false;
            let issued = start.elapsed().as_secs_f64();
            writeln!(self.journal, "DS2 request attempted · {}", hex(req)).unwrap();
            writeln!(
                self.log,
                "{}",
                serde_json::json!({"t":issued,"dir":"tx","data":hex(req)})
            )
            .unwrap();
            self.command(LINE, 8, &payload)?;
            self.collect(1300)?;
            self.line.start = None;
            if !self.tx_done || !self.rx.is_empty() {
                return Err("Unconfirmed DS2 transmission or incomplete envelope".into());
            }
            let reply = response(req, &self.line.bytes)?;
            if idx == 0 && reply != r.identity {
                return Err("Identity differs from reference. Fault reads withheld.".into());
            }
            writeln!(
                self.journal,
                "DS2 {:02X} · accepted {} byte reply",
                r.node,
                reply.len()
            )
            .unwrap();
        }
        Ok(())
    }
}
