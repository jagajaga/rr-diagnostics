//! SDD snapshot formatting is a reference for interpreting recorded payloads.
//! No request, module routing or ECU capabilities can be inferred from these tables.
use super::*;
use crate::Packet;
use std::collections::BTreeSet;

const UNVERIFIED_MAP: &str = "Map scaling unverified. Raw counts only.";

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Tables {
    fields: Vec<Measurement>,
    converters: BTreeMap<String, Converter>,
}
#[derive(Serialize, Deserialize)]
struct Converter {
    linear: Option<(f64, f64)>,
    unit: String,
    states: Vec<(f64, f64, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize, uniffi::Record)]
pub struct Measurement {
    pub key: u32,
    pub identifier: String,
    pub name: String,
    pub module: String,
    pub group: String,
    pub engine: String,
    pub subtype: String,
    pub length: u16,
    pub start: i16,
    pub end: i16,
    pub shift: u8,
    pub mask: u32,
    pub converter: String,
    pub unit: String,
    pub warning: String,
}
#[derive(Serialize, Debug, uniffi::Record)]
pub struct MeasurementPoint {
    pub time: f64,
    pub raw: u32,
    pub value: Option<f64>,
    pub state: Option<String>,
}
fn child<'a, 'b>(n: Node<'a, 'b>, tag: &str) -> Result<Node<'a, 'b>, String> {
    n.children()
        .find(|x| x.has_tag_name(tag))
        .ok_or_else(|| format!("Missing {tag}"))
}
fn text<'a>(n: Node<'a, '_>, tag: &str) -> Result<&'a str, String> {
    child(n, tag)?
        .text()
        .map(str::trim)
        .ok_or_else(|| format!("Missing text for {tag}"))
}
fn attr<'a>(n: Node<'a, '_>, key: &str) -> Result<&'a str, String> {
    n.attribute(key)
        .ok_or_else(|| format!("Missing attribute {key}"))
}
fn num<T: std::str::FromStr>(v: &str) -> Result<T, String> {
    v.parse().map_err(|_| format!("Invalid number {v}"))
}
impl Tables {
    pub(super) fn empty(&self) -> bool {
        self.fields.is_empty()
    }
    pub(super) fn read(f: &mut File) -> Result<Self, String> {
        let mut tables = Self::default();
        archive(f, 18520..=20373, 1960, |i, xml| {
            tables
                .converter(xml)
                .map_err(|e| format!("Converter {i} · {e}"))
        })?;
        archive(f, 20374..=20379, 1961, |i, xml| {
            tables
                .import(xml)
                .map_err(|e| format!("Snapshot {i} · {e}"))
        })?;
        let used: BTreeSet<_> = tables.fields.iter().map(|x| &x.converter).collect();
        tables.converters.retain(|name, _| used.contains(name));
        if tables.fields.len() != 6837 || tables.converters.len() != 509 {
            return Err(format!(
                "Incomplete measurement tables · {} fields and {} converters",
                tables.fields.len(),
                tables.converters.len()
            ));
        }
        Ok(tables)
    }
    fn converter(&mut self, xml: &str) -> Result<(), String> {
        let doc = Document::parse(xml).map_err(|e| e.to_string())?;
        let n = doc
            .root_element()
            .first_element_child()
            .ok_or("Missing converter")?;
        let name = attr(n, "id")?;
        let linear = match n.tag_name().name() {
            "LinearConverter" if attr(n, "offsetFirst")? == "true" => {
                Some((num(attr(n, "offset")?)?, num(attr(n, "multiplier")?)?))
            }
            "MapConverter" => None,
            _ => return Err("Unknown converter type".into()),
        };
        let unit = attr(child(child(n, "Properties")?, "outType")?, "unit")?.to_owned();
        let mut states = Vec::new();
        for row in n.children().filter(|x| x.has_tag_name("quantityState")) {
            let p = child(row, "Properties")?;
            let q = child(child(p, "range")?, "quantity")?;
            states.push((
                num(attr(q, "lowValue")?)?,
                num(attr(q, "highValue")?)?,
                text(p, "name")?.into(),
            ));
        }
        if self
            .converters
            .insert(
                name.into(),
                Converter {
                    linear,
                    unit,
                    states,
                },
            )
            .is_some()
        {
            return Err("Duplicate converter".into());
        }
        Ok(())
    }
    fn import(&mut self, xml: &str) -> Result<(), String> {
        let doc = Document::parse(xml).map_err(|e| e.to_string())?;
        for k in doc.descendants().filter(|n| n.has_tag_name("KeyedData")) {
            let props = child(k, "Properties")?;
            let did: u16 = num(text(props, "keySize")?)?;
            let length: u16 = num(text(props, "dataSize")?)?;
            for x in k.children().filter(|n| n.has_tag_name("ReadParameter")) {
                let p = child(x, "Properties")?;
                let mut qualifiers = BTreeMap::new();
                for a in [props, p] {
                    for t in a
                        .descendants()
                        .filter(|n| n.has_tag_name("STRING-TEST-TACTIC"))
                    {
                        let id = attr(t, "id")?;
                        if !matches!(id, "module" | "model" | "year" | "type" | "subType")
                            || qualifiers
                                .insert(id, text(child(t, "Properties")?, "string2")?)
                                .is_some()
                        {
                            return Err(format!("Unsupported condition {id}"));
                        }
                    }
                }
                let get = |key: &str| qualifiers.get(key).copied().unwrap_or("");
                if !matches!(get("model"), "" | "L322") {
                    continue;
                }
                let converter = attr(child(x, "SHORTCUT")?, "id")?;
                let c = self.converters.get(converter).ok_or("Converter missing")?;
                let start = num(x.attribute("lsbNumber").unwrap_or("0"))?;
                let end = num(x.attribute("msbNumber").unwrap_or("0"))?;
                let shift = num(x.attribute("shift").unwrap_or("0"))?;
                let mask = num::<i32>(attr(x, "mask")?)? as u32;
                let width = if start >= 0 && end >= start {
                    8 * ((end - start) as u32 + 1)
                } else {
                    0
                };
                let warning = if start < 0
                    || end as u16 >= length
                    || width > 32
                    || width < u32::from(shift) + 32 - mask.leading_zeros()
                    || mask == 0
                {
                    "Ambiguous byte range or mask. Conversion withheld."
                } else if did == 0x9a06 && start == 1 && shift == 4 {
                    "Disputed heater bit. SDD and a published L322 monitor use different bytes. Raw counts only."
                } else if c.linear.is_none() {
                    UNVERIFIED_MAP
                } else {
                    ""
                };
                self.fields.push(Measurement {
                    key: self.fields.len() as u32,
                    identifier: format!("{did:04X}"),
                    name: text(p, "name")?.to_owned(),
                    module: get("module").into(),
                    group: get("year").into(),
                    engine: get("type").into(),
                    subtype: get("subType").into(),
                    length,
                    start,
                    end,
                    shift,
                    mask,
                    converter: converter.into(),
                    unit: if warning.is_empty() {
                        c.unit.clone()
                    } else {
                        String::new()
                    },
                    warning: warning.into(),
                });
            }
        }
        Ok(())
    }
}

impl Measurement {
    fn matches(&self, group: &[&str], kind: &str, engine: &str) -> bool {
        (self.group.is_empty() || group.contains(&self.group.as_str()))
            && (self.engine.is_empty() || self.engine == kind)
            && (self.subtype.is_empty()
                || matches!(
                    (self.subtype.as_str(), engine),
                    ("3.6L", "3.6 TDV8") | ("4.4L", "4.4 TDV8")
                ))
    }
    fn extract(&self, c: &Converter, time: f64, data: &[u8]) -> Option<MeasurementPoint> {
        if data.len() != self.length as usize
            || self.start < 0
            || self.end < self.start
            || self.end - self.start >= 4
            || self.shift >= 32
            || 32 - self.mask.leading_zeros() + u32::from(self.shift)
                > 8 * ((self.end - self.start) as u32 + 1)
            || self.mask == 0
        {
            return None;
        }
        let bytes = data.get(self.start as usize..=self.end as usize)?;
        let raw =
            (bytes.iter().fold(0u32, |acc, &b| acc << 8 | u32::from(b)) >> self.shift) & self.mask;
        let value = c
            .linear
            .filter(|_| self.warning.is_empty())
            .map(|(off, mul)| (f64::from(raw) + off) * mul)
            .filter(|v| v.is_finite());
        let state = value.and_then(|v| {
            let mut matching = c.states.iter().filter(|(lo, hi, _)| *lo <= v && v <= *hi);
            let name = &matching.next()?.2;
            matching.next().is_none().then(|| name.clone())
        });
        Some(MeasurementPoint {
            time,
            raw,
            value,
            state,
        })
    }
}

// Raw logs may contain unrelated broadcasts. Interpret only single-frame candidates.
// Response mode already reassembles ISO-TP and strips PCI in the reader.
fn response(packet: &Packet, raw: bool) -> Option<(u16, &[u8])> {
    if packet.source.starts_with("K-line ")
        || packet.source.starts_with("DS2 ")
        || packet.source.starts_with("I-bus ")
    {
        return None;
    }
    let mut data = packet.bytes.as_slice();
    if raw {
        let n = *data.first()? as usize;
        if !(4..=7).contains(&n) || data.len() > 8 {
            return None;
        }
        data = data.get(1..=n)?;
    }
    match data {
        [0x62, hi, lo, rest @ ..] if !rest.is_empty() => {
            Some((u16::from_be_bytes([*hi, *lo]), rest))
        }
        _ => None,
    }
}

impl Sdd {
    // Only the complete unsigned payload is unambiguous. Never use a
    // warning alone to authorize a raw field, or infer units from its name.
    pub(crate) fn full_width_map(&self, f: &Measurement) -> bool {
        self.verified
            && f.warning == UNVERIFIED_MAP
            && f.unit.is_empty()
            && !f.name.is_empty()
            && !f.module.is_empty()
            && !f.group.is_empty()
            && f.start == 0
            && f.shift == 0
            && matches!((f.length, f.end, f.mask), (1, 0, 0xff) | (2, 1, 0xffff))
            && self
                .tables
                .converters
                .get(&f.converter)
                .is_some_and(|c| c.linear.is_none())
    }
    pub(crate) fn qualified_fields(&self, year: u16, engine: &str) -> Vec<Measurement> {
        let Some((groups, kind)) = applicable(year, engine) else {
            return vec![];
        };
        self.tables
            .fields
            .iter()
            .filter(|f| {
                !f.group.is_empty() && !f.module.is_empty() && f.matches(groups, kind, engine)
            })
            .cloned()
            .collect()
    }
    pub fn fields(&self, year: u16, engine: &str, query: &str) -> Vec<Measurement> {
        let Some((group, kind)) = applicable(year, engine) else {
            return vec![];
        };
        let q = query.trim().to_ascii_uppercase();
        self.tables
            .fields
            .iter()
            .filter(|m| {
                m.matches(group, kind, engine)
                    && (q.is_empty()
                        || m.identifier.starts_with(&q)
                        || m.module == q
                        || m.name.to_ascii_uppercase().contains(&q))
            })
            .cloned()
            .collect()
    }
    pub fn observed(
        &self,
        year: u16,
        engine: &str,
        source: &str,
        raw: bool,
        packets: &[Packet],
    ) -> Vec<Measurement> {
        let observed: BTreeSet<_> = packets
            .iter()
            .filter(|p| p.source == source)
            .filter_map(|p| response(p, raw))
            .map(|(id, data)| (id, data.len()))
            .collect();
        let mut hits = self.fields(year, engine, "");
        hits.retain(|m| {
            u16::from_str_radix(&m.identifier, 16)
                .is_ok_and(|id| observed.contains(&(id, m.length as usize)))
        });
        hits
    }
    pub fn series(
        &self,
        year: u16,
        engine: &str,
        key: u32,
        source: &str,
        raw: bool,
        packets: &[Packet],
    ) -> Vec<MeasurementPoint> {
        let Some((group, kind)) = applicable(year, engine) else {
            return vec![];
        };
        let Some(m) = self
            .tables
            .fields
            .get(key as usize)
            .filter(|m| m.matches(group, kind, engine))
        else {
            return vec![];
        };
        let Some(c) = self.tables.converters.get(&m.converter) else {
            return vec![];
        };
        let Ok(did) = u16::from_str_radix(&m.identifier, 16) else {
            return vec![];
        };
        packets
            .iter()
            .filter(|p| p.source == source)
            .filter_map(|p| {
                let (id, bytes) = response(p, raw)?;
                if id != did {
                    return None;
                }
                m.extract(c, p.time, bytes)
            })
            .collect()
    }
}

#[uniffi::export]
impl Sdd {
    pub fn has_measurements(&self) -> bool {
        !self.tables.empty()
    }
    pub fn search_measurements(
        &self,
        year: u16,
        engine: String,
        query: String,
    ) -> Vec<Measurement> {
        self.fields(year, &engine, &query)
    }
    pub fn observed_measurements(
        &self,
        year: u16,
        engine: String,
        source: String,
        raw: bool,
        packets: Vec<Packet>,
    ) -> Vec<Measurement> {
        self.observed(year, &engine, &source, raw, &packets)
    }
    pub fn measurement_series(
        &self,
        year: u16,
        engine: String,
        key: u32,
        source: String,
        raw: bool,
        packets: Vec<Packet>,
    ) -> Vec<MeasurementPoint> {
        self.series(year, &engine, key, &source, raw, &packets)
    }
}

#[cfg(test)]
pub(super) fn verify(db: &Sdd) {
    let rows = db.fields(2008, "3.6 TDV8", "");
    assert_eq!(rows.iter().filter(|m| m.group == "MY07").count(), 52);
    assert_eq!(
        rows.iter()
            .filter(|m| m.group == "MY07" && !m.engine.is_empty())
            .count(),
        15
    );
    for (identifier, reading) in [(0x04, 36.), (0x05, 72.)] {
        let p = Packet {
            time: 0.1,
            source: "test".into(),
            bytes: vec![
                0x62,
                5,
                identifier,
                0,
                if identifier == 4 { 100 } else { 200 },
            ],
            description: None,
        };
        let m = db
            .observed(2008, "3.6 TDV8", "test", false, std::slice::from_ref(&p))
            .into_iter()
            .find(|f| f.module == "PCM" && f.group == "MY07")
            .unwrap();
        assert_eq!(m.unit, "kg/h");
        assert!(
            db.series(
                2008,
                "4.2 V8 SC",
                m.key,
                "test",
                false,
                std::slice::from_ref(&p)
            )
            .is_empty()
        );
        assert_eq!(
            db.series(2008, "3.6 TDV8", m.key, "test", false, &[p])[0].value,
            Some(reading)
        );
    }
    let p = Packet {
        time: 0.1,
        source: "test".into(),
        bytes: vec![0x62, 0xf4, 0x0c, 0x0c, 0x80],
        description: None,
    };
    let rpm = db.observed(2008, "3.6 TDV8", "test", false, std::slice::from_ref(&p));
    assert_eq!(rpm.len(), 1);
    assert_eq!(
        db.series(2008, "3.6 TDV8", rpm[0].key, "test", false, &[p])[0].value,
        Some(800.)
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn map_database() -> Sdd {
        // Synthetic table. Exercise the same parser as the verified library.
        let mut db = Sdd::invalid(String::new());
        db.tables.converter(r#"<COMPONENT><MapConverter id="M"><Properties><outType unit="deg"/></Properties></MapConverter></COMPONENT>"#).unwrap();
        for (did, size, mask) in [(0xd902, 1, 0xff), (0xd906, 2, 0xffff)] {
            db.tables.import(&format!(r#"<COMPONENT><KeyedData><Properties><keySize>{did}</keySize><dataSize>{size}</dataSize>
              <enable><STRING-TEST-TACTIC id="module"><Properties><string2>TCCM</string2></Properties></STRING-TEST-TACTIC></enable></Properties>
              <ReadParameter mask="{mask}" lsbNumber="0" msbNumber="{}"><Properties><name>Test angle</name><enable>
              <STRING-TEST-TACTIC id="model"><Properties><string2>L322</string2></Properties></STRING-TEST-TACTIC>
              <STRING-TEST-TACTIC id="year"><Properties><string2>MY07</string2></Properties></STRING-TEST-TACTIC>
              </enable></Properties><SHORTCUT id="M"/></ReadParameter></KeyedData></COMPONENT>"#,size-1)).unwrap();
        }
        db.verified = true;
        db
    }

    #[test]
    fn raw_maps_reject_partial_or_conflicting_fields() {
        let mut db = map_database();
        let base = db.tables.fields[1].clone();
        assert!(db.full_width_map(&base));
        for change in [
            |m: &mut Measurement| m.mask >>= 1,
            |m: &mut Measurement| m.unit = "A".into(),
            |m: &mut Measurement| m.start = 1,
            |m: &mut Measurement| m.end = 0,
            |m: &mut Measurement| m.shift = 1,
            |m: &mut Measurement| m.length = 3,
            |m: &mut Measurement| m.warning = "Disputed bit".into(),
            |m: &mut Measurement| m.converter = "unknown".into(),
            |m: &mut Measurement| m.group.clear(),
            |m: &mut Measurement| m.module.clear(),
        ] {
            let mut field = base.clone();
            change(&mut field);
            assert!(!db.full_width_map(&field));
        }
        let count = |db: &Sdd| db.monitor_options(2008, "3.6 TDV8".into()).len();
        assert_eq!(count(&db), 2);
        db.tables.fields.push(base);
        assert_eq!(count(&db), 1);
        db.tables.fields.pop();
        db.tables.converters.get_mut("M").unwrap().linear = Some((0., 1.));
        assert_eq!(count(&db), 0);
        db.tables.converters.get_mut("M").unwrap().linear = None;
        db.verified = false;
        assert_eq!(count(&db), 0);
    }

    #[test]
    fn raw_maps_keep_unsigned_counts_and_reject_wrong_routes() {
        let db = map_database();
        let engine = "3.6 TDV8";
        let src = "hs0 18DAF119";
        let vin = "SALLMAM738A123456";
        let log = include_str!("../../tests/fixtures/unscaled.log");
        let a = db.reopen_measurement(log.into());
        assert_eq!(
            a.samples.iter().map(|r| r.value).collect::<Vec<_>>(),
            [32767., 32768., 65535.]
        );
        assert!(
            a.samples
                .iter()
                .all(|r| r.signal == "TCCM D906 · raw count (16-bit) · Test angle")
        );
        let points = db.series(2008, engine, 1, src, false, &a.packets);
        assert_eq!(points.len(), 3);
        assert!(
            points
                .iter()
                .all(|p| p.value.is_none() && p.state.is_none())
        );
        assert_eq!(points[2].raw, 65535);
        for bad in [
            log.replace("18DAF119", "18DAF12A"),
            log.replace("hs0", "ms0"),
            log.replace("0562D9068000", "0462D9068000"),
            log.replace("0562D9068000", "0562D9028000"),
            log.replace("incomplete\":false", "incomplete\":true"),
        ] {
            assert!(db.reopen_measurement(bad).samples.is_empty());
        }
        let mut frame = crate::FreezeFrame {
            source: src.into(),
            code: "P0000-00".into(),
            time: 1.,
            status: 9,
            record: 1,
            count: 2,
            data: vec![0xd9, 2, 128, 0xd9, 6, 0xff, 0xff],
        };
        let values = db.freeze_values(vin.into(), frame.clone());
        assert_eq!(
            values.iter().map(|r| r.value).collect::<Vec<_>>(),
            [128., 65535.]
        );
        assert!(values[0].signal.contains("raw count (8-bit)"));
        frame.data.pop();
        assert!(db.freeze_values(vin.into(), frame).is_empty());
    }

    fn database() -> Sdd {
        let mut db = Sdd::invalid("".into());
        db.tables.converter(r#"<COMPONENT><LinearConverter id="X" offsetFirst="true" offset="-10" multiplier="0.5"><Properties><outType unit="unit"/></Properties><quantityState><Properties><range><quantity lowValue="3" highValue="3"/></range><name>Test state</name></Properties></quantityState></LinearConverter></COMPONENT>"#).unwrap();
        db.tables.import(r#"<COMPONENT><KeyedData><Properties><keySize>4660</keySize><dataSize>3</dataSize><enable><STRING-TEST-TACTIC id="module"><Properties><string2>TEST</string2></Properties></STRING-TEST-TACTIC></enable></Properties>
        <ReadParameter mask="31" lsbNumber="1" msbNumber="2" shift="4"><Properties><name>Example</name><enable><STRING-TEST-TACTIC id="model"><Properties><string2>L322</string2></Properties></STRING-TEST-TACTIC><STRING-TEST-TACTIC id="year"><Properties><string2>MY07</string2></Properties></STRING-TEST-TACTIC><STRING-TEST-TACTIC id="type"><Properties><string2>V8DIESEL</string2></Properties></STRING-TEST-TACTIC></enable></Properties><SHORTCUT id="X"/></ReadParameter>
        <ReadParameter mask="1"><Properties><name>Other car</name><enable><STRING-TEST-TACTIC id="model"><Properties><string2>L319</string2></Properties></STRING-TEST-TACTIC></enable></Properties><SHORTCUT id="X"/></ReadParameter></KeyedData></COMPONENT>"#).unwrap();
        db
    }
    #[test]
    fn qualification_and_conversion() {
        let db = database();
        let log = "(1.0) can0 701#06621234FF010A00\n(1.1) can1 701#06621234FF000000\n(1.2) can0 701#05621234FF010A00\n(1.3) can0 701#06221234FF010A00\n";
        for raw in [true, false] {
            let a = crate::inspect_log(log.into(), raw);
            let match_count = |y, e| db.observed(y, e, "can0 701", raw, &a.packets).len();
            assert_eq!(match_count(2008, "3.6 TDV8"), 1);
            assert_eq!(match_count(2008, "4.2 V8 SC"), 0);
            assert_eq!(match_count(2010, "3.6 TDV8"), 0);
            let rows = db.series(2008, "3.6 TDV8", 0, "can0 701", raw, &a.packets);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].raw, 16);
            assert_eq!(rows[0].value, Some(3.));
            assert_eq!(rows[0].state.as_deref(), Some("Test state"));
            assert!(
                db.series(2008, "3.6 TDV8", 1, "can0 701", raw, &a.packets)
                    .is_empty()
            );
        }
    }

    #[test]
    fn no_invented_ranges_or_units() {
        let db = database();
        let mut field = db.tables.fields[0].clone();
        let c = &db.tables.converters["X"];
        field.warning = "Unverified".into();
        let point = field.extract(c, 1., &[1, 1, 1]).unwrap();
        assert_eq!((point.value, point.state), (None, None));
        for (start, end, shift) in [(-1, 1, 0), (2, 1, 1), (0, 3, 1), (0, 0, 5), (0, 1, 32)] {
            (field.start, field.end, field.shift) = (start, end, shift);
            assert!(field.extract(c, 0., &[0, 0, 0]).is_none());
        }
    }
}

#[cfg(test)]
pub(crate) fn test_monitor_library() -> std::sync::Arc<Sdd> {
    let mut db = Sdd::invalid(String::new());
    db.verified = true;
    db.tables.converters.insert(
        "fixture".into(),
        Converter {
            linear: Some((0., 0.1)),
            unit: "g/s".into(),
            states: vec![],
        },
    );
    for (group, engine) in [("MY07", "V8DIESEL"), ("MY10", "V8SC")] {
        db.tables.fields.push(Measurement {
            key: db.tables.fields.len() as u32,
            identifier: "0504".into(),
            name: "Test flow".into(),
            module: "PCM".into(),
            group: group.into(),
            engine: engine.into(),
            subtype: String::new(),
            length: 2,
            start: 0,
            end: 1,
            shift: 0,
            mask: 65535,
            converter: "fixture".into(),
            unit: "g/s".into(),
            warning: String::new(),
        });
    }
    std::sync::Arc::new(db)
}

#[cfg(test)]
impl Sdd {
    // Separate from the one-field fixture used to reject unknown snapshot DIDs.
    // Widths exercise different reply sizes. Values and scaling are synthetic.
    pub(crate) fn test_group_library() -> std::sync::Arc<Sdd> {
        let mut db = test_monitor_library();
        let fields = &mut std::sync::Arc::get_mut(&mut db).unwrap().tables.fields;
        let base = fields[0].clone();
        for (module, identifier, length) in [
            ("PCM", "0505", 2),
            ("PCM", "1412", 2),
            ("PCM", "F41F", 2),
            ("PCM", "128D", 2),
            ("PCM", "1294", 1),
            ("PCM", "DD01", 3),
            ("TCM", "DD02", 1),
            ("ACM", "DD03", 1),
        ] {
            fields.push(Measurement {
                key: fields.len() as u32,
                identifier: identifier.into(),
                module: module.into(),
                name: format!("Test {identifier}"),
                length,
                end: length as i16 - 1,
                mask: (1 << (length * 8)) - 1,
                ..base.clone()
            });
        }
        db
    }
}

#[cfg(test)]
impl Sdd {
    // Synthetic converter for the existing flow peer. Only converted values
    // 31 and 32 are unique. Value 33 has two matches, 34 has none.
    pub(crate) fn test_state_library() -> std::sync::Arc<Sdd> {
        let mut db = test_monitor_library();
        std::sync::Arc::get_mut(&mut db)
            .unwrap()
            .tables
            .converters
            .get_mut("fixture")
            .unwrap()
            .states = vec![
            (31., 31., "First".into()),
            (32., 33., "Second".into()),
            (33., 33., "Conflict".into()),
        ];
        db
    }
}
