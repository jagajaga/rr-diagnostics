//! Read-only links from Gradex symptom candidates to Odyssey references.
//! A matching title does not provide a test procedure or authorize any action.
use super::*;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Guidance {
    rules: Vec<Rule>,
    failures: BTreeMap<u8, String>,
}

#[derive(Serialize, Deserialize)]
struct Rule {
    group: String,
    id: String,
    module: String,
    code: String,
    failure: Option<u8>,
    path: String,
    symptom: Option<String>,
    procedure: String,
    title: String,
    linked: bool,
    conditions: Vec<Condition>,
    expressions: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Condition {
    pub(super) key: String,
    pub(super) value: String,
    pub(super) negated: bool,
}

#[derive(Clone, Debug, Serialize, uniffi::Record)]
pub struct Pinpoint {
    pub group: String,
    pub rule: String,
    pub module: String,
    pub code: String,
    pub subtype: Option<String>,
    pub symptom_path: String,
    pub symptom: Option<String>,
    pub procedure: String,
    pub title: String,
    pub linked: bool,
    pub profile_checks: Vec<String>,
    pub unresolved: Vec<String>,
}

impl Condition {
    pub(super) fn check(&self, kind: &str, engine: &str) -> Option<bool> {
        let actual = match self.key.as_str() {
            "CM_TYPE" | "TYPE" => kind,
            "CM_QUAL_FUEL" => {
                if kind.ends_with("DIESEL") {
                    "VAL_DIESEL"
                } else {
                    "VAL_UNLEADED"
                }
            }
            "CM_SUBTYPE" | "SUBTYPE" => match engine.split_whitespace().next()? {
                "3.6" => "3.6L",
                "4.4" => "4.4L",
                "5.0" => "5L",
                _ => return None,
            },
            _ => return None,
        };
        Some((actual == self.value) != self.negated)
    }
}

pub(super) fn attr<'a>(n: Node<'a, '_>, key: &str) -> Result<&'a str, String> {
    n.attribute(key)
        .ok_or_else(|| format!("Missing {key} in {}", n.tag_name().name()))
}

pub(super) fn one<'a, 'b>(n: Node<'a, 'b>, tag: &str) -> Result<Node<'a, 'b>, String> {
    let mut matches = n.descendants().filter(|x| x.has_tag_name(tag));
    let found = matches.next().ok_or_else(|| format!("Missing {tag}"))?;
    if matches.next().is_some() {
        return Err(format!("Multiple {tag}"));
    }
    Ok(found)
}

pub(super) fn taxonomy(text: &str) -> Result<BTreeMap<String, String>, String> {
    let doc = Document::parse(text).map_err(|e| e.to_string())?;
    let mut paths = BTreeMap::new();
    for item in doc
        .descendants()
        .filter(|n| n.has_tag_name("TAXONOMY-ITEM"))
    {
        let mut path = String::new();
        let mut names = vec![];
        let parents = item
            .ancestors()
            .filter(|n| n.has_tag_name("TAXONOMY-ITEM"))
            .collect::<Vec<_>>();
        for p in parents.into_iter().rev() {
            path.push('/');
            path.push_str(attr(p, "id")?);
            let name = p
                .children()
                .find(|x| x.has_tag_name("Properties"))
                .and_then(|x| x.children().find(|c| c.has_tag_name("name")))
                .and_then(|x| x.text())
                .ok_or("Missing symptom name")?;
            names.push(name.trim());
        }
        if paths.insert(path, names.join(" › ")).is_some() {
            return Err("Duplicate symptom path".into());
        }
    }
    Ok(paths)
}

fn parse_rule(
    node: Node,
    group: &str,
    paths: &BTreeMap<String, String>,
    links: &std::collections::BTreeSet<String>,
) -> Result<Rule, String> {
    let dtc = one(node, "VDATA-DTC")?;
    let proc = one(node, "procref")?;
    let procedure = attr(proc, "proc-uid-ref")?.to_owned();
    let mut conditions = vec![];
    let mut expressions = vec![];
    let mut path = None;
    for term in node
        .children()
        .filter(|n| n.has_tag_name("FORD-SYMPTOM-MAP-TERM"))
    {
        let symptom = one(term, "symptom")?;
        let negated = match term.attribute("not") {
            None => false,
            Some("true") => true,
            _ => return Err("Invalid negation".into()),
        };
        if symptom
            .children()
            .any(|n| n.has_tag_name("STRING-TEST-TACTIC"))
        {
            conditions.push(Condition {
                key: attr(one(symptom, "VDATA-QUALIFIER")?, "id")?.into(),
                value: one(symptom, "string2")?
                    .text()
                    .ok_or("Missing qualifier value")?
                    .into(),
                negated,
            });
        } else if negated {
            return Err("Unexpected negated symptom".into());
        } else if let Some(href) = symptom.attribute(("http://www.w3.org/1999/xlink", "href")) {
            let (_, fragment) = href.split_once('#').ok_or("Missing reference fragment")?;
            if let Some(key) = fragment.strip_prefix("SymptomList") {
                if path.replace(key.to_owned()).is_some() {
                    return Err("Multiple symptom paths".into());
                }
            } else {
                expressions.push(fragment.into())
            }
        } else if !symptom.children().any(|x| x == dtc) {
            return Err("Unknown symptom term".into());
        }
    }
    let path = path.ok_or("Missing symptom path")?;
    Ok(Rule {
        group: group.into(),
        id: attr(node, "id")?.into(),
        module: attr(dtc, "moduleId")?.into(),
        code: attr(dtc, "id")?.to_ascii_uppercase(),
        failure: dtc
            .attribute("failureCode")
            .map(str::parse::<u8>)
            .transpose()
            .map_err(|_| "Invalid failure code")?,
        symptom: paths.get(&path).cloned(),
        path,
        linked: links.contains(&procedure),
        procedure,
        title: attr(proc, "title")?.into(),
        conditions,
        expressions,
    })
}

impl Guidance {
    pub(super) fn empty(&self) -> bool {
        self.rules.is_empty()
    }
    pub(super) fn read(f: &mut File) -> Result<Self, String> {
        let mut index = Self::default();
        let mut paths = BTreeMap::new();
        archive(f, 18517..=18517, 1959, |_, text| {
            paths = taxonomy(text)?;
            Ok(())
        })?;
        archive(f, 11647..=11647, 1947, |_, text| {
            let doc = Document::parse(text).map_err(|e| e.to_string())?;
            for n in doc.descendants().filter(|n| n.has_tag_name("faultType")) {
                let number = attr(n, "number")?;
                if number == "-1" {
                    continue;
                }
                let value = number.parse::<u8>().map_err(|_| "Unknown fault type")?;
                index.failures.insert(
                    value,
                    n.text().ok_or("Missing fault text")?.trim().to_owned(),
                );
            }
            Ok(())
        })?;
        if paths.len() != 2010 || index.failures.len() != 256 {
            return Err("Incomplete symptom or subtype table".into());
        }
        for (group, spa, dir, english, total, resolved) in [
            ("MY04_5", 1381, 462, 18473, 41, 40),
            ("MY06", 1396, 477, 18474, 2430, 2164),
            ("MY07", 1462, 543, 18475, 4369, 3958),
            ("MY10", 1546, 627, 18476, 2754, 1942),
        ] {
            let mut links = std::collections::BTreeSet::new();
            archive(f, english..=english, 1957, |_, text| {
                let doc = Document::parse(text).map_err(|e| e.to_string())?;
                for n in doc
                    .descendants()
                    .filter(|n| n.has_tag_name("spa-pinpoint-procref"))
                {
                    links.insert(attr(n, "proc-uid")?.to_owned());
                }
                Ok(())
            })?;
            let start = index.rules.len();
            archive(f, spa..=spa, dir, |_, text| {
                let doc = Document::parse(text).map_err(|e| e.to_string())?;
                for n in doc
                    .descendants()
                    .filter(|n| n.has_tag_name("FORD-SYMPTOM-MAP-RULE"))
                {
                    index.rules.push(parse_rule(n, group, &paths, &links)?);
                }
                Ok(())
            })?;
            let rows = &index.rules[start..];
            if rows.len() != total || rows.iter().filter(|x| x.linked).count() != resolved {
                return Err(format!("Incomplete {group} test references"));
            }
        }
        Ok(index)
    }
}

impl Rule {
    fn candidate(
        &self,
        kind: &str,
        engine: &str,
        query: &str,
        failures: &BTreeMap<u8, String>,
    ) -> Option<Pinpoint> {
        let code = match self.failure {
            Some(f) => format!("{}-{f:02X}", self.code),
            None => self.code.clone(),
        };
        if !code.starts_with(query) && !self.module.starts_with(query) {
            return None;
        }
        let mut profile_checks = vec![];
        let mut unresolved = self.expressions.clone();
        for condition in &self.conditions {
            let label = format!(
                "{} {} {}",
                condition.key,
                if condition.negated { "≠" } else { "=" },
                condition.value
            );
            match condition.check(kind, engine) {
                Some(false) => return None,
                Some(true) => profile_checks.push(label),
                None => unresolved.push(label),
            }
        }
        Some(Pinpoint {
            group: self.group.clone(),
            rule: self.id.clone(),
            module: self.module.clone(),
            code,
            subtype: self.failure.and_then(|f| failures.get(&f).cloned()),
            symptom_path: self.path.clone(),
            symptom: self.symptom.clone(),
            procedure: self.procedure.clone(),
            title: self.title.clone(),
            linked: self.linked,
            profile_checks,
            unresolved,
        })
    }
}

#[uniffi::export]
impl Sdd {
    pub fn has_guidance(&self) -> bool {
        !self.guidance.empty()
    }
    pub fn pinpoints(&self, year: u16, engine: String, query: String) -> Vec<Pinpoint> {
        let Some((groups, kind)) = applicable(year, &engine) else {
            return vec![];
        };
        let prefix = if super::heater_alias(&query) {
            "AHCM".into()
        } else {
            query.trim().to_ascii_uppercase()
        };
        self.guidance
            .rules
            .iter()
            .filter(|r| groups.contains(&r.group.as_str()))
            .filter_map(|r| r.candidate(kind, &engine, &prefix, &self.guidance.failures))
            .collect()
    }
}

#[cfg(test)]
pub(super) fn verify(db: &Sdd) {
    assert_eq!(db.guidance.rules.len(), 9594);
    assert_eq!(
        db.pinpoints(2008, "3.6 TDV8".into(), String::new()).len(),
        3484
    );
    let search = |year, engine: &str, code: &str| db.pinpoints(year, engine.into(), code.into());
    let rows = search(2008, "3.6 TDV8", "P132B-22");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|x| x.linked
        && x.module == "PCM"
        && x.symptom.is_some()
        && x.subtype.is_some()
        && !x.unresolved.is_empty()));
    assert_eq!(rows[0].procedure, rows[1].procedure);
    assert_ne!(rows[0].symptom_path, rows[1].symptom_path);
    let other = search(2008, "3.6 TDV8", "P132B-21");
    assert_eq!(other.len(), 1);
    assert_ne!(other[0].procedure, rows[0].procedure);
    assert!(search(2008, "4.2 V8 SC", "P132B").is_empty());
    assert_eq!(search(2010, "3.6 TDV8", "P132B").len(), 5);
    assert!(search(2011, "4.4 TDV8", "P132B").is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retain_unknown_conditions_and_exclude_contradictions() {
        let xml = r##"<FORD-SYMPTOM-MAP-RULE id="1" xmlns:xlink="http://www.w3.org/1999/xlink">
        <procref proc-uid-ref="synthetic" title="Synthetic"/>
        <FORD-SYMPTOM-MAP-TERM><symptom><VDATA-DTC moduleId="EX" id="P0001" failureCode="34"/></symptom></FORD-SYMPTOM-MAP-TERM>
        <FORD-SYMPTOM-MAP-TERM><symptom xlink:href="#SymptomList/1/2"/></FORD-SYMPTOM-MAP-TERM>
        <FORD-SYMPTOM-MAP-TERM><symptom xlink:href="#OTHER"/></FORD-SYMPTOM-MAP-TERM>
        <FORD-SYMPTOM-MAP-TERM not="true"><symptom><STRING-TEST-TACTIC><VDATA-QUALIFIER id="CM_QUAL_FUEL"/><string2>VAL_DIESEL</string2></STRING-TEST-TACTIC></symptom></FORD-SYMPTOM-MAP-TERM>
        <FORD-SYMPTOM-MAP-TERM><symptom><STRING-TEST-TACTIC><VDATA-QUALIFIER id="OPTION"/><string2>HIGH</string2></STRING-TEST-TACTIC></symptom></FORD-SYMPTOM-MAP-TERM>
        </FORD-SYMPTOM-MAP-RULE>"##;
        let doc = Document::parse(xml).unwrap();
        let paths=taxonomy(r#"<TAXONOMY-SET><TAXONOMY-ITEM id="1"><Properties><name>Test</name></Properties><TAXONOMY-ITEM id="2"><Properties><name>Detail</name></Properties></TAXONOMY-ITEM></TAXONOMY-ITEM></TAXONOMY-SET>"#).unwrap();
        let mut db = Sdd::invalid("".into());
        db.guidance
            .rules
            .push(parse_rule(doc.root_element(), "MY07", &paths, &BTreeSet::new()).unwrap());
        let search = |y, e: &str, q: &str| db.pinpoints(y, e.into(), q.into());
        assert!(search(2008, "3.6 TDV8", "P0001").is_empty());
        assert!(search(2008, "4.2 V8 SC", "P0001-21").is_empty());
        assert!(search(2011, "5.0 V8 SC", "P0001-22").is_empty());
        let row = &search(2008, "4.2 V8 SC", "p0001-22")[0];
        assert!(!row.linked);
        assert_eq!(row.symptom.as_deref(), Some("Test › Detail"));
        assert_eq!(row.unresolved, ["OTHER", "OPTION = HIGH"]);
        assert_eq!(row.profile_checks, ["CM_QUAL_FUEL ≠ VAL_DIESEL"]);
        db.guidance.rules[0].failure = None;
        let search = |y, e: &str, q: &str| db.pinpoints(y, e.into(), q.into());
        assert!(search(2008, "4.2 V8 SC", "P0001-00").is_empty());
        assert_eq!(search(2008, "4.2 V8 SC", "ex")[0].code, "P0001");
    }
}
