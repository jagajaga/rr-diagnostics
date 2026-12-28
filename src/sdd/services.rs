//! Preserve the original catalogue separately from profile-specific rule evidence.
use super::{Document, File, Sdd, ServiceRule, applicable, archive, guidance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, uniffi::Record)]
pub struct ServiceReference {
    pub group: String,
    pub procedure_id: String,
    pub title: String,
    pub sources: Vec<String>,
    pub candidate_count: u32,
}

#[derive(Default)]
struct Candidates {
    sources: BTreeSet<String>,
    count: u32,
}

#[derive(Default)]
struct Group {
    titles: BTreeMap<String, String>,
    candidates: BTreeMap<String, Candidates>,
    rules: Vec<ServiceRule>,
}

impl Group {
    fn catalogue(&mut self, text: &str) -> Result<(), String> {
        let doc = Document::parse(text).map_err(|e| e.to_string())?;
        for entry in doc
            .descendants()
            .filter(|n| n.has_tag_name("pagmcp-servicefn-procref"))
        {
            let id = entry.attribute("proc-uid").ok_or("Missing service ID")?;
            let title = entry
                .attribute("title")
                .ok_or("Missing service title")?
                .trim();
            if title.is_empty()
                || id.is_empty()
                || self.titles.insert(id.into(), title.into()).is_some()
            {
                return Err("Invalid or duplicate service reference".into());
            }
        }
        Ok(())
    }

    fn recommendations(&mut self, group: &str, source: &str, text: &str) -> Result<(), String> {
        let doc = Document::parse(text).map_err(|e| e.to_string())?;
        for entry in doc
            .descendants()
            .filter(|n| n.has_tag_name("PAGMCP-SERVICEFN-CANDIDATE"))
        {
            let mut refs = entry
                .children()
                .filter(|n| n.has_tag_name("Properties"))
                .flat_map(|x| x.children())
                .filter(|n| n.has_tag_name("procref"));
            let id = refs
                .next()
                .and_then(|n| n.attribute("proc-uid-ref"))
                .ok_or("Missing procedure reference")?;
            if refs.next().is_some()
                || id.is_empty()
                || Some(id) != entry.attribute("id")
                || !id.bytes().all(|b| b.is_ascii_digit())
            {
                return Err("Ambiguous service candidate".into());
            }
            if self.titles.contains_key(id) {
                self.rules
                    .push(ServiceRule::parse(group, source, id, entry)?);
            }
            let candidate = self.candidates.entry(id.into()).or_default();
            candidate.sources.insert(source.into());
            candidate.count += 1;
        }
        Ok(())
    }

    fn matched(mut self, group: &str) -> Vec<ServiceReference> {
        self.candidates
            .into_iter()
            .filter_map(|(id, candidates)| {
                let title = self.titles.remove(&id)?;
                Some(ServiceReference {
                    group: group.into(),
                    procedure_id: id,
                    title,
                    sources: candidates.sources.into_iter().collect(),
                    candidate_count: candidates.count,
                })
            })
            .collect()
    }
}

// Installer and table offsets are fixed by the verified installer digest.
// Only these recommendation files contain service candidates in this edition.
pub(super) fn read(f: &mut File) -> Result<(Vec<ServiceReference>, Vec<ServiceRule>), String> {
    let folders = [
        "diag_rules",
        "kpmp_rules",
        "pdi_rules",
        "servfuncs_rules",
        "serviceshortcuts_rules",
    ];
    let mut rows = vec![];
    let mut rules = vec![];
    let mut paths = BTreeMap::new();
    archive(f, 18517..=18517, 1959, |_, text| {
        paths = guidance::taxonomy(text)?;
        Ok(())
    })?;
    for (group, english, indices, expected, count) in [
        ("MY04_5", 18473, [1375, 0, 1378, 1379, 1380], 4, 12),
        ("MY06", 18474, [1390, 1391, 1392, 1394, 1395], 45, 109),
        ("MY07", 18475, [1440, 1446, 1451, 1460, 1461], 55, 142),
        ("MY10", 18476, [1520, 1527, 1531, 1542, 1543], 108, 310),
    ] {
        let mut data = Group::default();
        archive(f, english..=english, 1957, |_, text| data.catalogue(text))?;
        if data.titles.len() != 441 {
            return Err(format!("Incomplete {group} service catalogue"));
        }
        for (index, folder) in indices.into_iter().zip(folders) {
            if index != 0 {
                archive(f, index..=index, (index - 919) as u16, |_, text| {
                    data.recommendations(group, folder, text)
                })?;
            }
        }
        let index = 1015 + (english - 18473);
        archive(f, index..=index, (index - 865) as u16, |_, text| {
            let expressions = Document::parse(text).map_err(|e| e.to_string())?;
            for rule in &mut data.rules {
                rule.resolve(&expressions, &paths)?;
            }
            Ok(())
        })?;
        if data.rules.len() != count as usize {
            return Err(format!("Missing {group} rules"));
        }
        rules.append(&mut data.rules);
        let matches = data.matched(group);
        if matches.len() != expected
            || matches.iter().map(|x| x.candidate_count).sum::<u32>() != count
        {
            return Err(format!("Incomplete {group} service recommendation links"));
        }
        rows.extend(matches);
    }
    Ok((rows, rules))
}

pub(super) fn normalize(query: &str) -> String {
    if super::heater_alias(query) || query.trim().eq_ignore_ascii_case("AHCM") {
        "heater".into()
    } else {
        query.trim().to_ascii_lowercase()
    }
}
impl ServiceReference {
    pub(super) fn matches(&self, q: &str) -> bool {
        self.procedure_id.starts_with(q)
            || self.title.to_ascii_lowercase().contains(q)
            || self.sources.iter().any(|source| source.contains(q))
    }
}
#[uniffi::export]
impl Sdd {
    pub fn has_services(&self) -> bool {
        !self.services.is_empty()
    }

    // Validate the profile, but only filter by group. A title alone does not
    // establish vehicle, engine, equipment or session applicability.
    pub fn services(&self, year: u16, engine: String, query: String) -> Vec<ServiceReference> {
        let Some((groups, _)) = applicable(year, &engine) else {
            return vec![];
        };
        let q = normalize(&query);
        self.services
            .iter()
            .filter(|row| groups.contains(&row.group.as_str()) && row.matches(&q))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<data>
    <FORD-SYMPTOM-MAP-RULE id="test">
    <FORD-SYMPTOM-MAP-TERM><Properties><symptom><VDATA-DTC moduleId="TEST" id="P0001"/></symptom></Properties></FORD-SYMPTOM-MAP-TERM>
    <PAGMCP-SERVICEFN-CANDIDATE id="123"><Properties><procref proc-uid-ref="123"/></Properties></PAGMCP-SERVICEFN-CANDIDATE>
    </FORD-SYMPTOM-MAP-RULE>
    <PAGMCP-SERVICEFN-CANDIDATE id="456"><Properties><procref proc-uid-ref="456"/></Properties></PAGMCP-SERVICEFN-CANDIDATE>
    </data>"#;
    #[test]
    fn intersect_and_search() {
        let mut data = Group::default();
        data.catalogue(
            r#"<data>
        <pagmcp-servicefn-procref proc-uid="123" title="Example inspection"/>
        <pagmcp-servicefn-procref proc-uid="789" title="No recommendation"/>
        </data>"#,
        )
        .unwrap();
        for src in ["pdi_rules", "diag_rules", "diag_rules"] {
            data.recommendations("MY07", src, XML).unwrap();
        }
        let mut db = Sdd::invalid(String::new());
        assert!(!db.has_services());
        db.services = data.matched("MY07");
        assert!(db.has_services());
        for q in ["", "12", "DIAG", "  INSPECT  "] {
            let rows = db.services(2008, "3.6 TDV8".into(), q.into());
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].procedure_id, "123");
            assert_eq!(rows[0].candidate_count, 3);
            assert_eq!(rows[0].sources, ["diag_rules", "pdi_rules"]);
        }
        assert!(
            db.services(2008, "3.6 TDV8".into(), "456".into())
                .is_empty()
        );
        assert!(db.services(2008, "5.0 V8".into(), "".into()).is_empty());
        assert!(db.services(2010, "3.6 TDV8".into(), "".into()).is_empty());
        assert_eq!(db.services(2006, "4.2 V8 SC".into(), "".into()).len(), 1);
    }
    #[test]
    fn reject_invalid_links() {
        for bad in [
            XML.replace("ref=\"123\"", "ref=\"000\""),
            XML.replace("procref ", "other "),
            XML.replace("123", ""),
        ] {
            assert!(
                Group::default()
                    .recommendations("MY07", "diag_rules", &bad)
                    .is_err()
            );
        }
        assert!(
            Group::default()
                .catalogue(
                    r#"<data>
            <pagmcp-servicefn-procref proc-uid="123" title="One"/>
            <pagmcp-servicefn-procref proc-uid="123" title="Two"/>
            </data>"#
                )
                .is_err()
        );
    }
}
