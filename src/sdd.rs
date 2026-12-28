//! Private, offline SDD 169 English fault and measurement library. No installer code is executed.
//! Only the exact verified distribution and its read-only data tables are supported.
mod packages;
pub use packages::{FactoryPackages, factory_packages};
mod guidance;
mod measurements;
#[cfg(test)]
pub(crate) use measurements::test_monitor_library;
mod service_rules;
mod services;
use service_rules::ServiceRule;
pub use service_rules::{ServiceBranch, ServiceEvidence};
mod workshop;
use flate2::read::DeflateDecoder;
use guidance::Guidance;
pub use guidance::Pinpoint;
use measurements::Tables;
pub use measurements::{Measurement, MeasurementPoint};
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
pub use services::ServiceReference;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
pub use workshop::{WorkshopLine, WorkshopScreen};

const SIZE: u64 = 3_497_211_865;
const SHA: &str = "b56b0d8426f532f3c217d3d481aa97a218c0b902c77b986fedf561df3ef48cb8";
// Deterministic sorted export from the independently checked 169 build.
const CACHE_SHA: &str = "6c95deb177eda8296788a287aa90dc58894711b8b20c4602f55cbe8e0b620661";
const GUIDANCE_SHA: &str = "699bbddbc3908b939d99fb07e04df4ac7541a0dc46bc1569eaae01f8c3c84bdd";
const MEASUREMENTS_SHA: &str = "5cf576ee66c346129cc2fbb0bee1662afb5a830c94cfb5abb5eaf48806686663";
const SERVICES_SHA: &str = "f690140431503291ee3329565636f2222c6fbf1b9f37cd5bf348dd7db749e548";
const WORKSHOP_SHA: &str = "5f50dfb558f16d50e397321ed3cc6b87080c2865c1846c4bf5d13aacc4782353";
const RULES_SHA: &str = "480e236a5891936ec561bf7b1e628f54dbeeba511b84de8b4a270290e316b42f";
// Independently reconstructed from the English XML and the prior cache.
const GENERAL_SHA: &str = "4ebe7ece890470a7b93a4453d629ff21beaf1e5ec9633c4242d2cec42b0710cf";
const MAX_CACHE: u64 = 48 * 1024 * 1024;
const EXPECTED: usize = 11524;
const HELP: std::ops::RangeInclusive<usize> = 11646..=17816;

#[derive(Clone, Debug, Serialize, Deserialize, uniffi::Record)]
pub struct Definition {
    pub group: String,
    pub module: String,
    pub engine: String,
    pub code: String,
    pub description: String,
    pub possible_causes: Vec<String>,
}
#[derive(Serialize, Deserialize, uniffi::Object)]
pub struct Sdd {
    source: String,
    entries: Vec<Definition>,
    #[serde(default, skip_serializing_if = "Tables::empty")]
    tables: Tables,
    #[serde(default, skip_serializing_if = "Guidance::empty")]
    guidance: Guidance,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    services: Vec<ServiceReference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    workshop: Vec<WorkshopScreen>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    service_rules: Vec<ServiceRule>,
    #[serde(skip)]
    error: String,
    #[serde(skip)]
    pub(crate) verified: bool,
}

fn read_exact_at(f: &mut File, addr: u64, size: usize) -> Result<Vec<u8>, String> {
    let mut buffer = vec![0; size];
    f.seek(SeekFrom::Start(addr))
        .and_then(|_| f.read_exact(&mut buffer))
        .map_err(|e| e.to_string())?;
    Ok(buffer)
}

fn inflate(blocks: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let mut data = blocks;
    let mut result = Vec::with_capacity(size);
    while !data.is_empty() {
        let n = u16::from_le_bytes(
            data.get(..2)
                .ok_or("Missing block size")?
                .try_into()
                .unwrap(),
        ) as usize;
        let block = data.get(2..2 + n).ok_or("Short InstallShield block")?;
        if n == 0 {
            return Err("Empty compressed block".into());
        }
        let input = block.chain(&[0, 0, 255, 255][..]);
        DeflateDecoder::new(input)
            .take((size - result.len() + 1) as u64)
            .read_to_end(&mut result)
            .map_err(|e| e.to_string())?;
        if result.len() > size {
            return Err("Block exceeds declared size".into());
        }
        data = &data[2 + n..];
    }
    if result.len() != size {
        return Err("Wrong entry length".into());
    }
    Ok(result)
}

fn verified_installer(path: &Path) -> Result<File, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let meta = f.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() != SIZE {
        return Err("Select the full SDD 169.00.001 installer.".into());
    }
    let mut digest = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    if digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        != SHA
    {
        return Err("Installer SHA-256 mismatch. No data imported.".into());
    }
    Ok(f)
}

fn load(path: &Path) -> Result<Sdd, String> {
    let mut f = verified_installer(path)?;
    let mut entries = Vec::new();
    let mut workshop = Vec::new();
    archive(&mut f, HELP, 1947, |index, text| {
        if text.contains("L322") {
            parse_help(text, &mut entries, &mut workshop)
                .map_err(|e| format!("Help entry {index} · {e}"))?;
        }
        Ok(())
    })?;
    entries.sort_by(|a, b| {
        (&a.code, &a.module, &a.group, &a.engine).cmp(&(&b.code, &b.module, &b.group, &b.engine))
    });
    workshop.sort_by(|a, b| {
        (&a.code, &a.module, &a.group, &a.engine).cmp(&(&b.code, &b.module, &b.group, &b.engine))
    });
    if workshop.len() != 9890
        || workshop
            .iter()
            .filter(|s| s.link == workshop::GENERAL)
            .count()
            != 1440
        || workshop.iter().map(|s| s.lines.len()).sum::<usize>() != 80273
    {
        return Err(format!(
            "Incomplete SDD workshop index · {} linked screens",
            workshop.len()
        ));
    }
    if entries.len() != EXPECTED {
        return Err(format!(
            "Incomplete SDD index · {} of {EXPECTED} definitions",
            entries.len()
        ));
    }
    let (services, service_rules) = services::read(&mut f)?;
    Ok(Sdd {
        source: SHA.into(),
        verified: true,
        entries,
        tables: Tables::read(&mut f)?,
        guidance: Guidance::read(&mut f)?,
        services,
        service_rules,
        workshop,
        error: String::new(),
    })
}

fn archive(
    f: &mut File,
    range: std::ops::RangeInclusive<usize>,
    directory: u16,
    mut process: impl FnMut(usize, &str) -> Result<(), String>,
) -> Result<(), String> {
    // Offsets verified from the UTF-16 Disk1 file records and data1.hdr table.
    const TABLE: u64 = 11765800 + 0x200 + 0x51e35 + 0x4e08;
    const DATA2: u64 = 27918041;
    let descriptors = read_exact_at(
        f,
        TABLE + (*range.start() * 87) as u64,
        range.clone().count() * 87,
    )?;
    for (index, d) in range.zip(descriptors.chunks_exact(87)) {
        let field = |i: usize| u64::from_le_bytes(d[i..i + 8].try_into().unwrap());
        let (size, n, pos) = (field(2), field(10), field(18));
        if d[..2] != [4, 0]
            || d[85..] != [2, 0]
            || d[62..64] != directory.to_le_bytes()
            || (size > 8_388_608 && !packages::vin_descriptor(directory, index, size, n, pos))
            || n > 8_388_608
            || pos > 3_465_227_656 - n
        {
            return Err(format!("Unexpected data descriptor {index}"));
        }
        let bytes = inflate(&read_exact_at(f, DATA2 + pos, n as usize)?, size as usize)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| format!("Invalid UTF-8 at {index}"))?;
        process(index, text)?;
    }
    Ok(())
}
fn qualification<'a>(n: Node<'a, '_>) -> Option<(&'a str, &'a str)> {
    if n.attribute("model") != Some("L322") {
        return None;
    }
    let group = n.attribute("year")?;
    let mut conditions = n.children().filter(|x| x.is_element());
    let engine = match conditions.next() {
        None => "",
        Some(q)
            if q.has_tag_name("qual")
                && q.attribute("type") == Some("TYPE")
                && conditions.next().is_none() =>
        {
            q.attribute("value")?
        }
        _ => return None,
    };
    Some((group, engine))
}

fn parse_help(
    text: &str,
    entries: &mut Vec<Definition>,
    workshop: &mut Vec<WorkshopScreen>,
) -> Result<(), String> {
    let doc = Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("dtcHelp") {
        return Ok(());
    }
    let code = root
        .children()
        .find(|n| n.has_tag_name("dtcCode"))
        .and_then(|n| n.text())
        .ok_or("Missing code")?
        .trim();
    let mut descriptions = BTreeMap::new();
    let mut words = BTreeMap::new();
    let mut screens = BTreeMap::new();
    let mut unambiguous = true;
    let mut links = BTreeMap::<_, Vec<_>>::new();
    let mut offers = BTreeMap::<_, Vec<_>>::new();
    for x in root.descendants().filter(Node::is_element) {
        match x.tag_name().name() {
            "dtcDescription" => {
                descriptions.insert(x.attribute("id"), x.text().unwrap_or("").trim());
            }
            "mnemonic" => {
                let name = x.attribute("name");
                let value = x.text().unwrap_or("").trim();
                if words.insert(name, value).is_some() || x.children().any(|n| n.is_element()) {
                    unambiguous = false;
                }
            }
            "helpScreen" => {
                if screens.insert(x.attribute("id"), x).is_some() {
                    unambiguous = false;
                }
            }
            "helpScreenDataName" => {
                let Some(id) = x.attribute("id") else {
                    continue;
                };
                for s in x
                    .children()
                    .filter(|n| n.has_tag_name("helpScreenSelection"))
                {
                    for q in s
                        .children()
                        .filter(|n| n.has_tag_name("helpScreenQualifier"))
                    {
                        // Count even unsupported equipment conditions. A second
                        // offer prevents treating a general page as the sole choice.
                        if q.attribute("model") == Some("L322")
                            && let Some(year) = q.attribute("year")
                        {
                            offers
                                .entry((id, year))
                                .or_default()
                                .push(x.attribute("name"));
                        }
                        if let Some(key) = qualification(q) {
                            links
                                .entry((id, key))
                                .or_default()
                                .push(s.attribute("helpScreenId"))
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for sel in root
        .descendants()
        .filter(|n| n.has_tag_name("dtcDescriptionSelection"))
    {
        for q in sel.children().filter(|n| n.has_tag_name("dtcQualifier")) {
            let Some((group, engine)) = qualification(q) else {
                continue;
            };
            let module = q.attribute("module").ok_or("Module missing")?;
            let label = descriptions
                .get(&sel.attribute("dtcDescriptionId"))
                .ok_or("Missing description")?;
            let code = match sel.attribute("faultType") {
                Some(v) => format!(
                    "{code}-{:02X}",
                    v.parse::<u8>().map_err(|_| "Invalid fault type")?
                ),
                None => code.into(),
            };
            let mut possible_causes = Vec::new();
            for (key, link) in [
                ("faultTypeHelpScreenDataNameId", "fault type"),
                ("helpScreenDataNameId", "base"),
            ] {
                let Some(id) = sel.attribute(key) else {
                    continue;
                };
                let (ids, general) = if let Some(ids) = links.get(&(id, (group, engine))) {
                    (ids, false)
                } else {
                    // A typed DTC may link to one unrestricted failure-type
                    // page. Recheck its entire source name and keep the DTC's
                    // engine filter. Never fill gaps from another model or year.
                    if engine.is_empty() || link != "fault type" {
                        continue;
                    }
                    let Some((base, suffix)) = code.rsplit_once('-') else {
                        continue;
                    };
                    let Some([Some(name)]) = offers.get(&(id, group)).map(Vec::as_slice) else {
                        continue;
                    };
                    if *name != format!("FLT_TYPE_{suffix}_DTC_{base}_{module}_HLP") {
                        continue;
                    }
                    let Some(ids) = links.get(&(id, (group, ""))) else {
                        continue;
                    };
                    (ids, true)
                };
                let [Some(screen_id)] = ids.as_slice() else {
                    continue;
                };
                let Some(screen) = screens.get(&Some(*screen_id)) else {
                    continue;
                };
                if unambiguous
                    && !screen_id.is_empty()
                    && let Some(lines) = workshop::lines(*screen, &words)
                {
                    workshop.push(WorkshopScreen {
                        group: group.into(),
                        engine: engine.into(),
                        module: module.into(),
                        code: code.clone(),
                        link: if general { workshop::GENERAL } else { link }.into(),
                        screen_id: (*screen_id).into(),
                        lines,
                    });
                }
                // Keep general advice out of engine-specific cause lists.
                if general {
                    continue;
                }
                for item in screen
                    .children()
                    .filter(|n| n.has_tag_name("helpScreenItem"))
                {
                    let Some(name) = item
                        .attribute("mnemonicName")
                        .filter(|s| s.starts_with("H_CAUSE_"))
                    else {
                        continue;
                    };
                    if let Some(cause) = words.get(&Some(name))
                        && !cause.is_empty()
                        && !possible_causes.iter().any(|c| c == cause)
                    {
                        possible_causes.push((*cause).to_string());
                    }
                }
            }
            entries.push(Definition {
                group: group.into(),
                module: module.into(),
                engine: engine.into(),
                code,
                description: (*label).into(),
                possible_causes,
            });
        }
    }
    Ok(())
}
#[uniffi::export]
pub fn breakpoint_note(year: u16) -> String {
    match year{
        2004=>"MY04_5 covers 2004.5 onward. Confirm build applicability before using a match.",
        2006=>"SDD lists both MY06 and MY07 for 2006. Verify the breakpoint and ECU before using a match.",
        _=>""
    }.into()
}
fn heater_alias(query: &str) -> bool {
    matches!(
        query.trim().to_ascii_lowercase().as_str(),
        "webasto"
            | "vebasko"
            | "fbh"
            | "fuel burning heater"
            | "fuel-burning heater"
            | "auxiliary heater"
    )
}
fn applicable(y: u16, e: &str) -> Option<(&'static [&'static str], &'static str)> {
    let group: &[&str] = match y {
        2004..=2005 => &["MY04_5"],
        2006 => &["MY06", "MY07"],
        2007..=2009 => &["MY07"],
        2010..=2012 => &["MY10"],
        _ => return None,
    };
    let engine = match e {
        "3.6 TDV8" | "4.4 TDV8" => "V8DIESEL",
        "3.0 Td6" => "STR6DIESEL",
        "4.2 V8 SC" | "5.0 V8 SC" => "V8SC",
        "4.4 V8 BMW" | "4.4 V8 AJ" | "5.0 V8" => "V8NA",
        _ => return None,
    };
    crate::profiles()
        .iter()
        .any(|p| p.year == y && p.engine == e)
        .then_some((group, engine))
}
impl Sdd {
    fn invalid(error: String) -> Self {
        Self {
            entries: vec![],
            tables: Tables::default(),
            guidance: Guidance::default(),
            services: vec![],
            service_rules: vec![],
            workshop: vec![],
            source: String::new(),
            error,
            verified: false,
        }
    }
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        if data.len() > MAX_CACHE as usize {
            return Err("Library too large".into());
        }
        let hash = Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        if ![
            CACHE_SHA,
            MEASUREMENTS_SHA,
            GUIDANCE_SHA,
            SERVICES_SHA,
            WORKSHOP_SHA,
            RULES_SHA,
            GENERAL_SHA,
        ]
        .contains(&hash.as_str())
        {
            return Err("Invalid or outdated library. Reimport SDD 169.".into());
        }
        let mut value: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if value.source != SHA || value.entries.len() != EXPECTED {
            return Err("Unexpected SDD library".into());
        }
        value.verified = true;
        Ok(value)
    }
}
#[uniffi::export]
impl Sdd {
    #[uniffi::constructor]
    pub fn import_installer(path: String) -> Self {
        load(Path::new(&path)).unwrap_or_else(Self::invalid)
    }
    #[uniffi::constructor]
    pub fn open(path: String) -> Self {
        let read = || -> Result<Self, String> {
            let mut b = Vec::new();
            if !std::fs::symlink_metadata(&path)
                .map_err(|e| e.to_string())?
                .is_file()
            {
                return Err("Expected a regular library".into());
            }
            File::open(path)
                .and_then(|f| f.take(MAX_CACHE + 1).read_to_end(&mut b))
                .map_err(|e| e.to_string())?;
            Self::from_bytes(&b)
        };
        read().unwrap_or_else(Self::invalid)
    }
    pub fn problem(&self) -> String {
        self.error.clone()
    }
    pub fn export_index(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
    pub fn search(&self, year: u16, engine: String, query: String) -> Vec<Definition> {
        let Some((group, kind)) = applicable(year, &engine) else {
            return vec![];
        };
        // Preserve the spelling in the verified index, including lowercase 0x.
        let q = query.trim();
        let heater = heater_alias(q);
        let matches = |s: &str| s.get(..q.len()).is_some_and(|v| v.eq_ignore_ascii_case(q));
        self.entries
            .iter()
            .filter(|r| {
                group.contains(&r.group.as_str())
                    && (r.engine.is_empty() || r.engine == kind)
                    && (matches(&r.code)
                        || matches(&r.module)
                        || (heater && r.module == "AHCM")
                        || (r.group == "MY07"
                            && r.module == "VDM"
                            && q.eq_ignore_ascii_case("ABS")))
            })
            .cloned()
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_prefix() {
        let mut db = Sdd::invalid(String::new());
        db.entries.push(Definition {
            group: "MY07".into(),
            engine: "V8DIESEL".into(),
            module: "PAM".into(),
            code: "0x000A".into(),
            description: "Synthetic".into(),
            possible_causes: vec![],
        });
        let find = |q: &str| db.search(2008, "3.6 TDV8".into(), q.into());
        for q in ["0x000A", "0X000a", " 0x00 ", "pam"] {
            let hits = find(q);
            assert_eq!(hits.len(), 1, "{q}");
            assert_eq!(hits[0].code, "0x000A");
        }
        for q in ["0x000B", "0x000A0", "é", "000A"] {
            assert!(find(q).is_empty());
        }
        assert!(
            db.search(2008, "4.2 V8 SC".into(), "0x000A".into())
                .is_empty()
        );
        assert!(
            db.search(2010, "3.6 TDV8".into(), "0x000A".into())
                .is_empty()
        );
    }
    #[test]
    fn restrict() {
        assert!(applicable(2004, "3.6 TDV8").is_none());
        assert!(applicable(2008, "5.0 V8").is_none());
        assert!(inflate(&[4, 0, 0], 4).is_err());
        assert!(Sdd::from_bytes(b"{}").is_err());
        let xml = r#"<dtcHelp><dtcCode>P0001</dtcCode><dtcDescriptionSelection dtcDescriptionId="1" faultType="34"><dtcQualifier module="TEST" model="L322" year="MY07"><qual type="TYPE" value="V8DIESEL"/></dtcQualifier><dtcQualifier module="IGNORED" model="L319" year="MY07"/></dtcDescriptionSelection><dtcDescription id="1">synthetic</dtcDescription></dtcHelp>"#;
        let mut entries = vec![];
        parse_help(xml, &mut entries, &mut vec![]).unwrap();
        let db = Sdd {
            source: String::new(),
            verified: false,
            entries,
            tables: Tables::default(),
            guidance: Guidance::default(),
            services: vec![],
            service_rules: vec![],
            workshop: vec![],
            error: String::new(),
        };
        assert_eq!(
            db.search(2008, "3.6 TDV8".into(), "TEST".into())[0].code,
            "P0001-22"
        );
        assert!(db.search(2008, "4.2 V8 SC".into(), "".into()).is_empty());
        assert!(db.search(2010, "3.6 TDV8".into(), "".into()).is_empty());
    }
    #[test]
    #[ignore = "requires local original installer, never distributed in CI"]
    fn genuine() {
        let db = Sdd::import_installer(std::env::var("SDD_FILE").unwrap());
        assert!(db.error.is_empty(), "{}", db.error);
        assert_eq!(db.entries.len(), EXPECTED);
        assert_eq!(
            db.entries
                .iter()
                .map(|r| &r.module)
                .collect::<BTreeSet<_>>()
                .len(),
            57
        );
        let abs = db.search(2008, "3.6 TDV8".into(), "abs".into());
        assert_eq!(abs.len(), 144);
        assert!(abs.iter().all(|d| d.module == "VDM" && d.group == "MY07"));
        let all = db.search(2008, "3.6 TDV8".into(), "".into());
        assert_eq!(all.len(), 2337);
        let p = db.search(2008, "3.6 TDV8".into(), "P132B-22".into());
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].possible_causes.len(), 5);
        let encoded = db.export_index();
        println!(
            "{} entries · {} bytes · {} linked cause lists",
            db.entries.len(),
            encoded.len(),
            db.entries
                .iter()
                .filter(|e| !e.possible_causes.is_empty())
                .count()
        );
        println!(
            "index digest {}",
            Sha256::digest(&encoded)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let mut loaded = Sdd::from_bytes(&encoded).unwrap();
        assert!(loaded.export_index() == encoded);
        measurements::verify(&loaded);
        assert!(loaded.has_guidance());
        guidance::verify(&loaded);
        assert!(loaded.has_services());
        assert_eq!(
            loaded.services(2008, "3.6 TDV8".into(), "".into()).len(),
            55
        );
        assert!(loaded.has_workshop());
        let target = loaded.workshop(2008, "3.6 TDV8".into(), "PCM".into(), "P132B-22".into());
        assert_eq!(target.len(), 1);
        assert_eq!(target[0].screen_id, "34773");
        assert!(
            target[0]
                .lines
                .iter()
                .any(|l| l.reference == "H_ACTION_286" && l.logger)
        );
        assert_eq!(
            loaded
                .workshop
                .iter()
                .filter(|s| s.group == "MY07" && matches!(s.engine.as_str(), "" | "V8DIESEL"))
                .count(),
            1079
        );
        assert_eq!(
            loaded
                .workshop
                .iter()
                .flat_map(|s| &s.lines)
                .filter(|l| l.logger)
                .count(),
            399
        );
        assert!(loaded.has_general_workshop());
        let general = loaded.workshop(2008, "4.2 V8 SC".into(), "PCM".into(), "P0154-00".into());
        assert_eq!(general.len(), 2);
        assert_eq!(general[0].link, workshop::GENERAL);
        assert_eq!(general[0].screen_id, "23528");
        assert_eq!(general[1].link, "base");
        assert!(
            !loaded
                .workshop(2008, "3.6 TDV8".into(), "PCM".into(), "P0154-00".into())
                .iter()
                .any(|s| s.screen_id == "23528")
        );
        assert!(
            loaded
                .workshop(2008, "3.6 TDV8".into(), "PCM".into(), "P0336-31".into())
                .iter()
                .all(|s| s.link == "fault type")
        );
        assert_eq!(
            loaded.workshop(2010, "3.6 TDV8".into(), "GSM".into(), "U0001-88".into())[0].screen_id,
            "52237"
        );
        service_rules::verify(&loaded);
        loaded.workshop.retain(|s| s.link != workshop::GENERAL);
        let prior = Sdd::from_bytes(&loaded.export_index()).unwrap();
        assert!(prior.has_service_rules() && prior.has_workshop() && !prior.has_general_workshop());
        loaded.service_rules.clear();
        let older = Sdd::from_bytes(&loaded.export_index()).unwrap();
        assert!(older.has_workshop() && !older.has_service_rules());
        loaded.workshop.clear();
        let services = Sdd::from_bytes(&loaded.export_index()).unwrap();
        assert!(!services.has_workshop() && services.has_services());
        loaded.services.clear();
        let previous = Sdd::from_bytes(&loaded.export_index()).unwrap();
        assert!(!previous.has_services() && previous.has_guidance());
        loaded.guidance = Guidance::default();
        let old = Sdd::from_bytes(&loaded.export_index()).unwrap();
        assert!(!old.has_guidance() && old.has_measurements());
        loaded.tables = Tables::default();
        let legacy = Sdd::from_bytes(&loaded.export_index()).unwrap();
        assert!(!legacy.has_measurements());
        assert_eq!(
            legacy.search(2008, "3.6 TDV8".into(), "".into()).len(),
            2337
        );
        let mut modified = encoded.clone();
        modified[500] ^= 1;
        assert!(Sdd::from_bytes(&modified).is_err());
        if let Ok(path) = std::env::var("SDD_INDEX") {
            std::fs::write(path, encoded).unwrap();
        }
    }
}
