//! Offline SDD session summaries. See docs/configuration.md for the two
//! stylesheet paths that define these fields. Never load or execute stylesheets.
mod baseline;
pub use baseline::*;
mod comparison;
pub use comparison::*;

use roxmltree::{Document, Node, ParsingOptions};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Read};

#[derive(Clone, Debug, Default, Serialize, uniffi::Record)]
pub struct ConfigurationReport {
    pub error: String,
    #[serde(skip)]
    pub fingerprint: String,
    pub active: String,
    pub vehicle: String,
    pub year: u16,
    pub sources: Vec<ConfigurationSource>,
    pub warnings: Vec<String>,
    pub settings: Vec<ConfigurationSetting>,
}

#[derive(Clone, Debug, Serialize, uniffi::Record)]
pub struct ConfigurationSource {
    pub name: String,
    pub role: String,
    pub source_type: String,
    pub validity: String,
    pub upload: String,
}

#[derive(Clone, Debug, Serialize, uniffi::Record)]
pub struct ConfigurationSetting {
    pub key: String,
    pub group: String,
    pub title: String,
    pub scope: String,
    pub value: String,
    pub differences: Vec<ConfigurationDifference>,
    pub unavailable: Vec<String>,
}

#[derive(Clone, Debug, Serialize, uniffi::Record)]
pub struct ConfigurationDifference {
    pub source: String,
    pub value: String,
}

type Result<T> = std::result::Result<T, &'static str>;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const INVALID: &str =
    "Expected an SDD car configuration summary with one active source and a parameter table.";
const CONFLICT: &str = "Duplicate, unknown or contradictory configuration source or parameter. Check the original SDD summary.";
const LARGE: &str = "This summary exceeds the supported SDD table limits.";
const READ: &str = "Choose a readable, regular XML file up to 8 MiB.";
const ENCODING: &str = "Choose UTF-8 XML or UTF-16 XML with a byte order mark.";

#[uniffi::export]
pub fn read_configuration(path: String) -> ConfigurationReport {
    load(&path).unwrap_or_else(|error| ConfigurationReport {
        error: error.into(),
        ..Default::default()
    })
}

// The session label, full VIN and structured values never enter the exported summary.
struct Snapshot {
    report: ConfigurationReport,
    vin: Option<String>,
    session: Option<String>,
    values: std::collections::BTreeMap<String, Cell>,
}

fn load(path: &str) -> Result<ConfigurationReport> {
    Ok(snapshot(path)?.report)
}

fn snapshot(path: &str) -> Result<Snapshot> {
    let info = fs::symlink_metadata(path).map_err(|_| READ)?;
    if !info.is_file() || info.len() > MAX_FILE {
        return Err(READ);
    }
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.read(true).open(path).map_err(|_| READ)?;
    if !file.metadata().map_err(|_| READ)?.is_file() {
        return Err(READ);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| READ)?;
    if bytes.len() as u64 != info.len() {
        return Err(READ);
    }
    snapshot_bytes(bytes)
}

fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn snapshot_bytes(bytes: Vec<u8>) -> Result<Snapshot> {
    // Bind consent to the same bytes we parse, including the original encoding.
    let fingerprint = fingerprint(&bytes);
    let xml = match bytes.get(..2) {
        Some([0xff, 0xfe] | [0xfe, 0xff]) => {
            if bytes.len() % 2 != 0 {
                return Err(ENCODING);
            }
            let convert = if bytes[0] == 0xff {
                u16::from_le_bytes
            } else {
                u16::from_be_bytes
            };
            let units: Vec<_> = bytes[2..]
                .chunks_exact(2)
                .map(|p| convert([p[0], p[1]]))
                .collect();
            String::from_utf16(&units).map_err(|_| ENCODING)?
        }
        _ => String::from_utf8(bytes).map_err(|_| ENCODING)?,
    };
    let mut snapshot = parse_snapshot(&xml)?;
    snapshot.report.fingerprint = fingerprint;
    Ok(snapshot)
}

fn one<'a>(node: Node<'a, 'a>, name: &str) -> Result<Option<Node<'a, 'a>>> {
    let mut iter = node.children().filter(|n| n.has_tag_name(name));
    let first = iter.next();
    if iter.next().is_some() {
        return Err(CONFLICT);
    }
    Ok(first)
}

fn required<'a>(node: Node<'a, 'a>, name: &str) -> Result<Node<'a, 'a>> {
    one(node, name)?.ok_or(INVALID)
}

fn bounded(value: &str, max: usize) -> Result<String> {
    if value.len() > max {
        return Err(LARGE);
    }
    Ok(value.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn attribute(node: Node, name: &str) -> Result<String> {
    bounded(node.attribute(name).unwrap_or_default(), 128)
}

fn name(node: Node) -> Result<String> {
    let id = attribute(node, "name")?;
    if id.is_empty() {
        return Err(INVALID);
    }
    Ok(id)
}

fn content(node: Node) -> Result<String> {
    let mut s = String::new();
    for text in node.descendants().filter(Node::is_text) {
        s.push_str(text.text().unwrap_or_default());
        if s.len() > 512 {
            return Err(LARGE);
        }
    }
    bounded(&s, 512)
}

fn label(node: Node, tag: &str) -> Result<String> {
    let Some(container) = one(node, tag)? else {
        return Ok(String::new());
    };
    let Some(text) = one(container, "text")? else {
        return Ok(String::new());
    };
    content(one(text, "tm")?.unwrap_or(text))
}

// Keep the raw data alongside its rendered value. The same text can be
// assigned to two different underlying values. Only explicit mismatches count.
#[derive(Default, PartialEq, Eq)]
struct Cell {
    text: String,
    kind: String,
    formatted: String,
    raw: String,
}

impl Cell {
    fn read(source: Node) -> Result<Self> {
        let Some(v) = one(source, "value")? else {
            return Ok(Self::default());
        };
        let mut cell = Self::default();
        if let Some(text) = one(v, "text")? {
            cell.text = content(one(text, "tm")?.unwrap_or(text))?;
        }
        if let Some(data) = one(v, "data")? {
            cell.formatted = attribute(data, "formatted")?;
            cell.kind = attribute(data, "type")?;
            cell.raw = content(data)?;
        }
        Ok(cell)
    }

    fn display(&self) -> Result<String> {
        let mut parts = Vec::new();
        if !self.text.is_empty() {
            parts.push(self.text.clone());
        }
        if !self.formatted.is_empty() {
            parts.push(
                format!("{} {}", self.kind, self.formatted)
                    .trim()
                    .to_owned(),
            );
        }
        if !self.raw.is_empty() {
            parts.push(format!("raw {}", self.raw));
        }
        bounded(&parts.join(" · "), 1024)
    }
}

fn setting(node: Node, report: &ConfigurationReport) -> Result<(ConfigurationSetting, Cell)> {
    let mut cell = Cell::default();
    let mut s = ConfigurationSetting {
        key: name(node)?,
        group: label(node, "group_name")?,
        title: label(node, "param_name")?,
        scope: attribute(node, "scope")?,
        value: String::new(),
        differences: vec![],
        unavailable: vec![],
    };
    if let Some(active) = one(node, "parameter_active")? {
        if let Some(src) = one(active, "source")? {
            if src.has_attribute("name") && name(src)? != report.active {
                return Err(CONFLICT);
            }
            cell = Cell::read(src)?;
            s.value = cell.display()?;
        }
    }
    let mut seen = HashSet::new();
    for tag in ["parameter_mismatch", "parameter_not_available"] {
        let Some(list) = one(node, tag)? else {
            continue;
        };
        for src in list.children().filter(Node::is_element) {
            if !src.has_tag_name("source") {
                return Err(INVALID);
            }
            let source = name(src)?;
            if !report.sources.iter().any(|r| r.name == source) || !seen.insert(source.clone()) {
                return Err(CONFLICT);
            }
            if tag == "parameter_mismatch" {
                if source == report.active {
                    return Err(CONFLICT);
                }
                s.differences.push(ConfigurationDifference {
                    source,
                    value: Cell::read(src)?.display()?,
                });
            } else {
                if source == report.active && !s.value.is_empty() {
                    return Err(CONFLICT);
                }
                s.unavailable.push(source);
            }
        }
    }
    // In CCF_PARAMETER_MISMATCH.xslt a row-specific mismatch wins.
    // Otherwise an unavailable upload applies to every row, even those
    // without an explicit parameter_not_available entry. Upload 0 renders
    // as dashes and supplies no evidence of either state.
    for src in &report.sources {
        if src.upload == "2" && !seen.contains(&src.name) {
            if src.name == report.active && !s.value.is_empty() {
                return Err(CONFLICT);
            }
            s.unavailable.push(src.name.clone());
        }
    }
    Ok((s, cell))
}

#[cfg(test)]
fn parse(xml: &str) -> Result<ConfigurationReport> {
    Ok(parse_snapshot(xml)?.report)
}

fn parse_snapshot(xml: &str) -> Result<Snapshot> {
    let mut recognized_vin = None;
    let doc = Document::parse_with_options(
        xml,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 300_000,
            ..Default::default()
        },
    )
    .map_err(|_| "Invalid or unsupported XML. Open an SDD ccf_summary export without a DTD.")?;
    let root = doc.root_element();
    if !root.has_tag_name("ccf_summary")
        || root
            .descendants()
            .any(|n| n.is_element() && n.tag_name().namespace().is_some())
    {
        return Err(INVALID);
    }
    let mut report = ConfigurationReport {
        active: content(required(required(root, "ccf_session")?, "session_active")?)?,
        ..Default::default()
    };
    if report.active.is_empty() || report.active.len() > 128 {
        return Err(INVALID);
    }
    let mut vins = root.descendants().filter(|n| n.has_tag_name("full_vin"));
    if let Some(node) = vins.next() {
        let vin = content(node)?.to_ascii_uppercase();
        if vins.next().is_some() {
            return Err(CONFLICT);
        }
        if let Some(profile) = crate::identify(vin.clone()) {
            report.year = profile.year;
            report.vehicle = format!("{}••••••", &vin[..11]);
            // Both current and legacy SDD 169 stylesheets use //full_vin.
            recognized_vin = Some(vin);
        }
    }
    if report.year == 0 {
        report
            .warnings
            .push("Missing or unrecognized L322 VIN. Vehicle applicability is unknown.".into());
    }
    for src in required(root, "ccf_source")?
        .children()
        .filter(Node::is_element)
    {
        if !src.has_tag_name("source") {
            return Err(INVALID);
        }
        if report.sources.len() == 16 {
            return Err(LARGE);
        }
        let id = name(src)?;
        if report.sources.iter().any(|s| s.name == id) {
            return Err(CONFLICT);
        }
        report.sources.push(ConfigurationSource {
            name: id,
            role: attribute(src, "role")?,
            // SDD 169 CCF_SUMMARY.xslt distinguishes these exact literals.
            source_type: match src.attribute("type") {
                Some("module") => "module",
                Some("file") => "file",
                _ => "unknown",
            }
            .into(),
            validity: attribute(src, "validity")?,
            upload: attribute(src, "upload")?,
        });
    }
    let active = report
        .sources
        .iter()
        .find(|s| s.name == report.active)
        .ok_or(CONFLICT)?;
    if active.validity != "1" || active.upload != "1" {
        report.warnings.push("SDD did not confirm a normally available, valid active source. Treat its values as uncertain.".into());
    }
    for source in &report.sources {
        if source.name != report.active && source.validity != "1" && source.upload != "2" {
            report.warnings.push(format!(
                "{} · SDD validity is uncertain. Check the original source.",
                source.name
            ));
        }
    }
    if let Some(check) = one(root, "validity_check")? {
        for module in check.children().filter(Node::is_element) {
            if !module.has_tag_name("module") {
                return Err(INVALID);
            }
            let issue = format!(
                "{} · {} · {}",
                name(module)?,
                attribute(module, "type")?,
                content(module)?
            );
            report.warnings.push(bounded(&issue, 768)?);
            if report.warnings.len() > 32 {
                return Err(LARGE);
            }
        }
    }
    let mut values = std::collections::BTreeMap::new();
    for node in required(root, "ccf_data")?
        .children()
        .filter(Node::is_element)
    {
        if !node.has_tag_name("parameter") {
            return Err(INVALID);
        }
        if report.settings.len() == 4096 {
            return Err(LARGE);
        }
        let (item, cell) = setting(node, &report)?;
        if values.insert(item.key.clone(), cell).is_some() {
            return Err(CONFLICT);
        }
        report.settings.push(item);
    }
    if report.settings.is_empty() {
        return Err(INVALID);
    }
    // IDS DVD 114 v5, appendix A. Preserve every reported difference.
    if (2005..=2009).contains(&report.year)
        && report.settings.iter().any(|s| {
            !s.differences.is_empty()
                && [&s.key, &s.title].iter().any(|name| {
                    name.split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|token| {
                            token.eq_ignore_ascii_case("LCS") || token.eq_ignore_ascii_case("AZCS")
                        })
                })
        })
    {
        report.warnings.push("On 2005–09 Range Rovers, one setting can change several LCS or AZCS values. Check the individual setting before treating any difference as a fault.".into());
    }
    match active.source_type.as_str() {
        "module" => (),
        "file" => report
            .warnings
            .push("The active source is a file. It cannot establish current ECU settings.".into()),
        _ => report.warnings.push(
            "Active source type unknown. Check the original session before comparing settings."
                .into(),
        ),
    }
    // Never return the value of system/session. A template can omit it.
    let session = match one(root, "system")? {
        Some(system) => one(system, "session")?
            .map(content)
            .transpose()?
            .filter(|v| !v.is_empty()),
        None => None,
    };
    Ok(Snapshot {
        session,
        report,
        vin: recognized_vin,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = include_str!("../tests/fixtures/ccf.xml");

    #[test]
    fn reads_source_roles_and_explicit_mismatches() {
        let r = read_configuration("tests/fixtures/ccf.xml".into());
        assert_eq!(r.error, "");
        assert_eq!((r.year, r.vehicle.as_str()), (2008, "SALLMAM738A••••••"));
        assert_eq!(r.active, "IPC_SYSTEM");
        assert_eq!(r.sources[1].role, "backup");
        assert_eq!(r.sources[0].source_type, "module");
        assert_eq!(r.sources[2].source_type, "file");
        assert_eq!(r.settings.len(), 3);
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("Factory record"));
        let audio = &r.settings[0];
        assert_eq!(audio.scope, "personalisation");
        assert_eq!(audio.title, "Synthetic listening profile");
        assert_eq!(audio.differences[0].value, "Concert");
        assert_eq!(r.settings[1].value, "BIN 4 · raw 04");
        assert_eq!(r.settings[1].differences.len(), 0);
        assert!(!serde_json::to_string(&r).unwrap().contains("123456"));
    }

    #[test]
    fn aggregate_warning_needs_matching_vehicle_and_difference() {
        for xml in [
            XML.replace("TEST_AUDIO", "LCS_GM"),
            XML.replace("Synthetic listening profile", "Azcs SA"),
        ] {
            let r = parse(&xml).unwrap();
            assert!(r.warnings.iter().any(|w| w.contains("AZCS")));
            assert_eq!(r.settings[0].differences[0].value, "Concert");
            let later = parse(&xml.replace("SALLMAM738A", "SALLMAME4AA")).unwrap();
            assert_eq!(later.year, 2010);
            assert!(!later.warnings.iter().any(|w| w.contains("AZCS")));
        }
        for xml in [
            XML.replace("TEST_COUNT", "LCS"),
            XML.replace("TEST_AUDIO", "ALCS"),
        ] {
            assert!(
                !parse(&xml)
                    .unwrap()
                    .warnings
                    .iter()
                    .any(|w| w.contains("AZCS"))
            );
        }
    }

    #[test]
    fn distinguishes_global_missing_row_missing_and_unknown() {
        let r = parse(XML).unwrap();
        assert!(r.settings.iter().all(|s| s.unavailable == ["AS_BUILT"]));
        for code in ["0", "1"] {
            let r = parse(&XML.replace("upload=\"2\"", &format!("upload=\"{code}\""))).unwrap();
            assert_eq!(r.settings[0].unavailable, ["AS_BUILT"]);
            assert!(r.settings[1].unavailable.is_empty());
            assert!(r.settings[1].differences.is_empty());
        }
        let r = parse(&XML.replace("<text><tm>Studio</tm></text>", "")).unwrap();
        assert!(r.settings[0].value.is_empty());
        assert_eq!(r.settings[0].differences.len(), 1);
    }

    #[test]
    fn warns_without_vehicle_or_confirmed_source() {
        let r = parse(
            &XML.replace("SALLMAM738A123456", "unidentified")
                .replace("validity=\"1\"", "validity=\"0\""),
        )
        .unwrap();
        assert_eq!(r.year, 0);
        assert!(r.vehicle.is_empty());
        assert!(r.warnings.iter().any(|w| w.contains("VIN")));
        assert!(r.warnings.iter().any(|w| w.contains("active source")));
        assert!(r.warnings.iter().any(|w| w.contains("PCM_SYSTEM")));
    }

    #[test]
    fn rejects_conflicts_without_partial_results() {
        for (find, change) in [
            ("TEST_COUNT", "TEST_AUDIO"),
            ("PCM_SYSTEM", "IPC_SYSTEM"),
            (
                "<parameter_not_available><source name=\"AS_BUILT\"",
                "<parameter_not_available><source name=\"PCM_SYSTEM\"",
            ),
            (
                "<parameter_mismatch><source name=\"PCM_SYSTEM\"",
                "<parameter_mismatch><source name=\"OTHER\"",
            ),
            ("<session_active>IPC_SYSTEM", "<session_active>UNKNOWN"),
            (
                "<parameter_active><source name=\"IPC_SYSTEM\"",
                "<parameter_active><source name=\"PCM_SYSTEM\"",
            ),
            ("</ccf_data>", "</ccf_data><ccf_data/>"),
            ("</full_vin>", "</full_vin><full_vin/>"),
        ] {
            let xml = XML.replace(find, change);
            assert_ne!(xml, XML);
            assert_eq!(parse(&xml).unwrap_err(), CONFLICT, "{find}");
        }
    }

    #[test]
    fn rejects_templates_dtd_and_oversized_tables() {
        assert!(parse("<ccf_summary><ccf_data/></ccf_summary>").is_err());
        assert!(
            parse(&XML.replace("<ccf_summary>", "<!DOCTYPE ccf_summary><ccf_summary>")).is_err()
        );
        assert!(parse(&XML.replace("<ccf_data>", "<ccf_data xmlns=\"other\">")).is_err());
        assert_eq!(
            parse(&XML.replace("Studio", &"x".repeat(513))).unwrap_err(),
            LARGE
        );
        let entries = (0..4094)
            .map(|i| format!("<parameter name=\"test{i}\"/>"))
            .collect::<String>();
        assert_eq!(
            parse(&XML.replace("</ccf_data>", &format!("{entries}</ccf_data>"))).unwrap_err(),
            LARGE
        );
    }

    #[test]
    fn bounded_unicode_files_and_no_symlinks() {
        let dir = std::env::temp_dir().join(format!("rr-ccf-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("summary.xml");
        for endian in [u16::to_le_bytes as fn(u16) -> [u8; 2], u16::to_be_bytes] {
            let xml = XML.replace("UTF-8", "UTF-16").replace("Studio", "Été");
            let bytes = std::iter::once(0xfeff)
                .chain(xml.encode_utf16())
                .flat_map(endian)
                .collect::<Vec<_>>();
            fs::write(&path, bytes).unwrap();
            assert_eq!(
                load(path.to_str().unwrap()).unwrap().settings[0].value,
                "Été"
            );
        }
        #[cfg(unix)]
        {
            let link = dir.join("link.xml");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert_eq!(load(link.to_str().unwrap()).unwrap_err(), READ);
        }
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_FILE + 1)
            .unwrap();
        assert_eq!(load(path.to_str().unwrap()).unwrap_err(), READ);
        let failed = read_configuration(dir.to_str().unwrap().into());
        assert!(!failed.error.is_empty() && failed.settings.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
