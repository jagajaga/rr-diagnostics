//! One-shot private lookups. The L322 VIN index never enters Sdd or its cache.
use super::{Document, File, Path, archive, verified_installer};
use sha2::{Digest, Sha256};

const DIRECTORY: u16 = 1986;
const VIN_INDEX: usize = 107747;
const AS_BUILT: usize = 107748;
const CURRENT: usize = 107766;
const LEGACY: usize = 107769;
const INVALID: &str = "Invalid or conflicting SDD package metadata. No match returned.";

pub(super) fn vin_descriptor(dir: u16, index: usize, size: u64, n: u64, pos: u64) -> bool {
    (dir, index, size, n, pos) == (DIRECTORY, VIN_INDEX, 12_317_810, 958_496, 1_283_634_677)
}

#[derive(Default, Debug, uniffi::Record)]
pub struct FactoryPackages {
    pub error: String,
    pub as_built: String,
    pub software: String,
    pub size_bytes: u64,
    pub current: bool,
    pub legacy: bool,
}

#[uniffi::export]
pub fn factory_packages(path: String, vin: String, part: String) -> FactoryPackages {
    lookup(
        Path::new(&path),
        &vin.trim().to_ascii_uppercase(),
        part.trim(),
    )
    .unwrap_or_else(|error| FactoryPackages {
        error,
        ..Default::default()
    })
}

fn lookup(path: &Path, vin: &str, part: &str) -> Result<FactoryPackages, String> {
    if vin.is_empty() && part.is_empty() {
        return Err("Enter a full L322 VIN or a software part number.".into());
    }
    if !vin.is_empty()
        && !(vin.len() == 17
            && (vin.starts_with("SALLM") || vin.starts_with("SALM"))
            && vin
                .bytes()
                .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase() && !b"IOQ".contains(&c)))
    {
        return Err("Enter a full 17-character L322 VIN.".into());
    }
    if !part.is_empty()
        && !((3..=64).contains(&part.len())
            && part.starts_with(|c: char| c.is_ascii_alphanumeric())
            && part.ends_with(|c: char| c.is_ascii_alphanumeric())
            && part.bytes().any(|b| b.is_ascii_digit())
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            && !part.to_ascii_lowercase().ends_with(".zip"))
    {
        return Err("Enter the exact software part number without a file extension.".into());
    }

    let mut f = verified_installer(path)?;
    let mut result = FactoryPackages::default();
    if !vin.is_empty() {
        let name = read(&mut f, VIN_INDEX, |s| vin_package(s, vin))?;
        if let Some(id) = name {
            let item = read(&mut f, AS_BUILT, |s| package(s, &id, "AsBuilt"))?;
            if item.is_none_or(|p| p.kind != "zip") {
                return Err(INVALID.into());
            }
            result.as_built = id;
        }
    }
    if !part.is_empty() {
        let id = format!("{part}.zip");
        let current = read(&mut f, CURRENT, |s| package(s, &id, "CalJLR"))?;
        let legacy = read(&mut f, LEGACY, |s| package(s, &id, "CalJLR"))?;
        result.add_software(id, current, legacy)?;
    }
    Ok(result)
}

impl FactoryPackages {
    fn add_software(
        &mut self,
        id: String,
        a: Option<Package>,
        b: Option<Package>,
    ) -> Result<(), String> {
        if a.is_some() && b.is_some() && a != b {
            return Err(INVALID.into());
        }
        self.current = a.is_some();
        self.legacy = b.is_some();
        if let Some(p) = a.or(b) {
            self.size_bytes = p.size;
            self.software = id;
        }
        Ok(())
    }
}

// Authenticate the exact inflated XML as well as the entire installer. This
// also catches a concurrent change after the full file check.
fn read<T>(f: &mut File, i: usize, parse: impl Fn(&str) -> Result<T, String>) -> Result<T, String> {
    let sha = match i {
        VIN_INDEX => "6c8e5cfca7ea6de752824ea9e841b2669ac4c6801515e39ae00f42b97f43ea2f",
        AS_BUILT => "2b716c7e95fd2f1977444a05e2ed71d4d4c6fbf45b5a9e3d762b13eb814f3192",
        CURRENT => "84d2b3cb7fdefcc23fc97a999c6a027409add314b65a7f4163b3bb8d453f39ac",
        LEGACY => "23f20e8281c14d24fe6790b19f085453fa69539039822833eaa46f4e95b94c51",
        _ => return Err(INVALID.into()),
    };
    let mut result = None;
    archive(f, i..=i, DIRECTORY, |_, s| {
        if crate::gateway::hex(&Sha256::digest(s.as_bytes())).to_ascii_lowercase() != sha {
            return Err(INVALID.into());
        }
        result = Some(parse(s)?);
        Ok(())
    })?;
    result.ok_or_else(|| INVALID.into())
}

fn unique<T>(
    s: &str,
    root: &str,
    row: &str,
    key: &str,
    parse: impl FnOnce(roxmltree::Node<'_, '_>) -> Result<T, String>,
) -> Result<Option<T>, String> {
    let doc = Document::parse(s).map_err(|_| INVALID)?;
    let parent = doc.root_element();
    if !parent.has_tag_name(root) {
        return Err(INVALID.into());
    }
    let mut hits = parent
        .children()
        .filter(|n| n.has_tag_name(row) && n.attribute("id") == Some(key));
    let Some(hit) = hits.next() else {
        return Ok(None);
    };
    if hits.next().is_some() {
        return Err(INVALID.into());
    }
    parse(hit).map(Some)
}

fn vin_package(s: &str, vin: &str) -> Result<Option<String>, String> {
    unique(s, "VINIndex", "VIN", vin, |row| {
        let id = row.attribute("package").ok_or(INVALID)?;
        let stem = id
            .strip_prefix("L322_")
            .and_then(|v| v.strip_suffix(".zip"))
            .ok_or(INVALID)?;
        let fields: Vec<_> = stem.split('_').collect();
        if !(2..=3).contains(&fields.len())
            || fields[0].len() != 4
            || fields
                .iter()
                .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(INVALID.into());
        }
        Ok(id.to_owned())
    })
}

#[derive(Debug, PartialEq)]
struct Package {
    size: u64,
    checksum: String,
    kind: String,
}

fn package(s: &str, id: &str, source: &str) -> Result<Option<Package>, String> {
    let hit = unique(s, "SOFTWARE_FILE_LIST", "SOFTWARE", id, |row| {
        if row.attribute("dsfmtype") != Some(source) {
            return Ok(None);
        }
        Ok(Some(Package {
            size: row
                .attribute("size")
                .and_then(|s| s.parse().ok())
                .filter(|&n| n > 0)
                .ok_or(INVALID)?,
            checksum: row
                .attribute("checksum")
                .filter(|s| !s.is_empty())
                .ok_or(INVALID)?
                .to_owned(),
            kind: row
                .attribute("type")
                .filter(|s| !s.is_empty())
                .ok_or(INVALID)?
                .to_owned(),
        }))
    })?;
    Ok(hit.flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    const VIN: &str = "SALLMAM738A123456";

    #[test]
    fn exact_descriptor_exception_only() {
        let d = [1986, 107747, 12_317_810, 958_496, 1_283_634_677];
        let check = |x: [u64; 5]| vin_descriptor(x[0] as u16, x[1] as usize, x[2], x[3], x[4]);
        assert!(check(d));
        for i in 0..5 {
            let mut bad = d;
            bad[i] += 1;
            assert!(!check(bad));
        }
    }

    #[test]
    fn malformed_query_or_unverified_file_never_produces_a_match() {
        for (vin, part) in [
            ("", ""),
            ("SALLM", "TEST-1"),
            ("SALLMAM73IA123456", ""),
            (VIN, "../TEST-1"),
            ("", "TEST-1.zip"),
            ("", "TEST"),
            ("", "TEST 1"),
            ("", "TEST-1"),
            (VIN, "TEST-1"),
        ] {
            let r = factory_packages("Cargo.toml".into(), vin.into(), part.into());
            assert!(!r.error.is_empty() && !r.error.contains(VIN));
            assert!(
                r.as_built.is_empty()
                    && r.software.is_empty()
                    && r.size_bytes == 0
                    && !r.current
                    && !r.legacy
            );
            assert_eq!(
                r.error.starts_with("Select"),
                matches!((vin, part), ("", "TEST-1") | (VIN, "TEST-1"))
            );
        }
    }

    #[test]
    fn exact_vin_or_no_match() {
        let row = format!(r#"<VIN id="{VIN}" package="L322_2007_20.zip"/>"#);
        let table = |rows: &str| format!("<VINIndex>{rows}</VINIndex>");
        assert_eq!(
            vin_package(&table(&row), VIN).unwrap().as_deref(),
            Some("L322_2007_20.zip")
        );
        assert_eq!(vin_package(&table(&row), &VIN[..16]).unwrap(), None);
        let duplicate = format!("{row}{}", row.replace("_20", "_21"));
        for bad in [
            duplicate,
            row.replace("L322", "L320"),
            row.replace("20.zip", "../20.zip"),
        ] {
            assert_eq!(vin_package(&table(&bad), VIN).unwrap_err(), INVALID);
        }
    }

    #[test]
    fn software_is_exact_and_conflicts_fail_closed() {
        let row =
            r#"<SOFTWARE id="TEST-1.zip" size="87" checksum="123" type="DATA" dsfmtype="CalJLR"/>"#;
        let table = |rows: &str| format!("<SOFTWARE_FILE_LIST>{rows}</SOFTWARE_FILE_LIST>");
        let parse = |rows: &str| package(&table(rows), "TEST-1.zip", "CalJLR");
        assert!(parse(&row.repeat(2)).is_err());
        assert!(parse(&row.replace("87", "0")).is_err());
        assert!(parse(&row.replace("CalJLR", "DiffJLR")).unwrap().is_none());
        for miss in ["TEST-11.zip", "test-1.zip", "TEST-1", "TEST1.zip"] {
            assert!(package(&table(row), miss, "CalJLR").unwrap().is_none());
        }
        for other in [
            row.replace("87", "88"),
            row.replace("123", "124"),
            row.replace("DATA", "EXE"),
        ] {
            let mut out = FactoryPackages::default();
            assert!(
                out.add_software(
                    "TEST-1.zip".into(),
                    parse(row).unwrap(),
                    parse(&other).unwrap()
                )
                .is_err()
            );
            assert!(out.software.is_empty() && out.size_bytes == 0 && !out.current && !out.legacy);
        }
        for (current, legacy) in [(true, true), (false, true), (true, false), (false, false)] {
            let mut out = FactoryPackages::default();
            out.add_software(
                "TEST-1.zip".into(),
                parse(if current { row } else { "" }).unwrap(),
                parse(if legacy { row } else { "" }).unwrap(),
            )
            .unwrap();
            assert_eq!((out.current, out.legacy), (current, legacy));
            assert_eq!(out.size_bytes, if current || legacy { 87 } else { 0 });
            assert_eq!(
                out.software,
                if current || legacy { "TEST-1.zip" } else { "" }
            );
        }
    }

    #[test]
    #[ignore = "Set SDD_FILE to the full 169.00.001 installer"]
    fn original_package_inventory() {
        let path = std::env::var("SDD_FILE").unwrap();
        // Locate a private MY08 example by ordinal without printing or storing its VIN.
        let mut f = verified_installer(Path::new(&path)).unwrap();
        let vin = read(&mut f, VIN_INDEX, |s| {
            let doc = Document::parse(s).map_err(|_| INVALID)?;
            let id = doc
                .root_element()
                .children()
                .filter(|n| n.has_tag_name("VIN"))
                .nth(69183)
                .and_then(|n| n.attribute("id"))
                .ok_or(INVALID)?;
            Ok(id.to_owned())
        })
        .unwrap();
        let profile = crate::identify(vin.clone()).unwrap();
        assert_eq!((profile.year, profile.engine.as_str()), (2008, "3.6 TDV8"));
        // Unrelated later 4.4 part. The two results are independent.
        let out = factory_packages(
            path.clone(),
            vin.to_ascii_lowercase(),
            "BH42-12K532-NCK".into(),
        );
        assert!(out.error.is_empty(), "{}", out.error);
        assert_eq!(out.as_built, "L322_2007_20.zip");
        assert!(out.current && out.legacy);
        assert_eq!(out.software, "BH42-12K532-NCK.zip");
        assert_eq!(out.size_bytes, 148155);
        assert!(!format!("{out:?}").contains(&vin));
        let out = factory_packages(path.clone(), String::new(), "8H42-12K532-AE".into());
        assert!(out.error.is_empty() && !out.current && out.legacy && out.as_built.is_empty());
        assert_eq!(out.size_bytes, 94170);
        let out = factory_packages(path, VIN.into(), String::new());
        assert!(out.error.is_empty() && out.as_built.is_empty() && out.software.is_empty());
    }
}
