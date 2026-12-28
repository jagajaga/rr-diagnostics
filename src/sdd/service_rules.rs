//! Evidence behind a service reference, never a procedure or permission to run it.
//! The private cache retains individual terms, including opposite session branches.
use super::{
    Document, Node, Sdd, ServiceReference, applicable,
    guidance::{Condition, attr, one},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
pub(super) struct ServiceRule {
    group: String,
    procedure_id: String,
    source: String,
    rule: String,
    terms: Vec<Term>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Qualifier,
    Dtc,
    Expression,
    Symptom,
    Global,
}

#[derive(Serialize, Deserialize)]
struct Term {
    kind: Kind,
    key: String,
    value: String,
    negated: bool,
    links: Vec<String>,
}

#[derive(Serialize, uniffi::Record)]
pub struct ServiceBranch {
    pub source: String,
    pub rule: String,
    pub checks: Vec<String>,
    pub conflicts: Vec<String>,
    pub unresolved: Vec<String>,
    pub links: Vec<String>,
}

#[derive(Serialize, uniffi::Record)]
pub struct ServiceEvidence {
    pub reference: ServiceReference,
    pub branches: Vec<ServiceBranch>,
}

const HREF: (&str, &str) = ("http://www.w3.org/1999/xlink", "href");
fn child<'a, 'b>(node: Node<'a, 'b>) -> Result<Node<'a, 'b>, String> {
    let mut list = node.children().filter(Node::is_element);
    let first = list.next().ok_or("Missing service term")?;
    if list.next().is_some() {
        return Err("Compound service term".into());
    }
    Ok(first)
}

fn dtc(node: Node) -> Result<(String, String), String> {
    let module = attr(node, "moduleId")?.to_owned();
    let mut code = attr(node, "id")?.to_ascii_uppercase();
    if let Some(raw) = node.attribute("failureCode") {
        let byte = raw
            .parse::<u8>()
            .map_err(|_| "Invalid service fault subtype")?;
        code.push_str(&format!("-{byte:02X}"));
    }
    Ok((module, code))
}

fn symptom(key: &str, paths: &BTreeMap<String, String>) -> Result<String, String> {
    let name = key
        .strip_prefix("SymptomList")
        .and_then(|path| paths.get(path))
        .ok_or("Missing service symptom")?;
    Ok(format!("{key} · {name}"))
}

fn fragment(href: &str) -> Result<String, String> {
    let (_, id) = href.split_once('#').ok_or("Missing service fragment")?;
    percent_encoding::percent_decode_str(id)
        .decode_utf8()
        .map(|s| s.into_owned())
        .map_err(|_| "Invalid service fragment".into())
}

impl Term {
    fn parse(node: Node) -> Result<Self, String> {
        let negated = match node.attribute("not") {
            None => false,
            Some("true") => true,
            _ => return Err("Invalid service negation".into()),
        };
        let s = one(node, "symptom")?;
        let (kind, key, value) = if let Some(href) = s.attribute(HREF) {
            if s.children().any(|n| n.is_element()) {
                return Err("Ambiguous service link".into());
            }
            let key = fragment(href)?;
            let kind = if key.starts_with("SymptomList/") {
                Kind::Symptom
            } else if href.contains("/Expressions/") {
                Kind::Expression
            } else if href.contains("/Values/Globals.xml#") {
                Kind::Global
            } else {
                return Err("Unrecognized service link".into());
            };
            (kind, key, String::new())
        } else {
            let test = child(s)?;
            match test.tag_name().name() {
                "STRING-TEST-TACTIC" => (
                    Kind::Qualifier,
                    attr(one(test, "VDATA-QUALIFIER")?, "id")?.into(),
                    one(test, "string2")?
                        .text()
                        .ok_or("Missing service qualifier")?
                        .into(),
                ),
                "VDATA-DTC" => {
                    let (m, c) = dtc(test)?;
                    (Kind::Dtc, m, c)
                }
                _ => return Err("Unexpected service condition".into()),
            }
        };
        Ok(Self {
            kind,
            key,
            value,
            negated,
            links: vec![],
        })
    }
    fn resolve(&mut self, doc: &Document, paths: &BTreeMap<String, String>) -> Result<(), String> {
        match self.kind {
            Kind::Symptom => self.links.push(symptom(&self.key, paths)?),
            Kind::Dtc => self.links.push(format!("{} {}", self.key, self.value)),
            Kind::Expression => {
                let mut sets = doc.descendants().filter(|n| {
                    n.has_tag_name("EXPRESSION") && n.attribute("id") == Some(&self.key)
                });
                let set = sets.next().ok_or("Missing service expression")?;
                if sets.next().is_some() {
                    return Err("Duplicate service expression".into());
                }
                for row in set.children().filter(Node::is_element) {
                    if !row.has_tag_name("AND") {
                        return Err("Unrecognized service expression".into());
                    }
                    // Only one leaf per row in the referenced L322 expressions.
                    let leaf = child(row)?;
                    let label = match leaf.tag_name().name() {
                        "SHORTCUT" => symptom(
                            &fragment(leaf.attribute(HREF).ok_or("Missing shortcut path")?)?,
                            paths,
                        )?,
                        "VDATA-DTC" => {
                            let (m, c) = dtc(leaf)?;
                            format!("{m} {c}")
                        }
                        _ => return Err("Unrecognized service expression entry".into()),
                    };
                    self.links.push(label);
                }
                if self.links.is_empty() {
                    return Err("Empty service expression".into());
                }
            }
            _ => {}
        }
        Ok(())
    }
}

// Keep the source test alongside each gloss. A session flag never grants access.
fn condition_label(c: &Condition) -> String {
    let raw = format!(
        "{} {} {}",
        c.key,
        if c.negated { "≠" } else { "=" },
        c.value
    );
    let meaning = match (c.key.as_str(), c.value.as_str()) {
        ("CM_TYPE", "V8DIESEL") => "V8 diesel",
        ("CM_TYPE", "STR6DIESEL") => "Straight-six diesel",
        ("CM_SUBTYPE", "3.6L") => "3.6 litre engine",
        ("CM_SUBTYPE", "4.4L") => "4.4 litre engine",
        ("CM_QUAL_FUEL", "VAL_DIESEL") => "Diesel fuel",
        ("CM_QUAL_FUEL", "VAL_UNLEADED") => "Unleaded petrol",
        ("CM_QUAL_NOT_RESTRICTED", "TRUE") => "Unrestricted SDD session",
        ("CM_QUAL_NOT_RESTRICTED", "FALSE") => "Restricted SDD session",
        ("CM_QUAL_AUXH", "VAL_AUXH") => "Auxiliary heater fitted",
        ("CM_QUAL_DPF", "VAL_DPF_FITTED") => "Diesel particulate filter fitted",
        ("CM_QUAL_TYRE_MONITORING", "VAL_TYRE_MONITOR") => "Tyre pressure monitoring fitted",
        ("CM_QUAL_RAIN_SENSE", "VAL_RAIN_SENSE_FITTED") | ("CM_RAIN_SENSE", "RAIN") => {
            "Rain sensor fitted"
        }
        ("CM_QUAL_NAVIGATION_SYSTEM", "VAL_NAVIGATION_SYSTEM") => "Navigation fitted",
        ("CM_QUAL_REAR_DIFF_LOCK", "VAL_REAR_DIFF_LOCK") => "Rear differential lock fitted",
        ("REPAIRER_TYPE", "REPAIRER_ACCREDITED") => "Accredited repairer",
        _ => return raw,
    };
    if c.negated {
        format!("Excludes {meaning} · {raw}")
    } else {
        format!("{meaning} · {raw}")
    }
}

impl ServiceRule {
    pub(super) fn parse(group: &str, source: &str, id: &str, entry: Node) -> Result<Self, String> {
        let node = entry
            .ancestors()
            .find(|p| p.has_tag_name("FORD-SYMPTOM-MAP-RULE"))
            .ok_or("Service reference outside a rule")?;
        if one(node, "PAGMCP-SERVICEFN-CANDIDATE")? != entry {
            return Err("Ambiguous service candidate".into());
        }
        let terms = node
            .children()
            .filter(|n| n.has_tag_name("FORD-SYMPTOM-MAP-TERM"))
            .map(Term::parse)
            .collect::<Result<Vec<_>, _>>()?;
        if terms.is_empty() {
            return Err("Missing service rule conditions".into());
        }
        Ok(Self {
            group: group.into(),
            procedure_id: id.into(),
            source: source.into(),
            rule: attr(node, "id")?.into(),
            terms,
        })
    }
    pub(super) fn resolve(
        &mut self,
        doc: &Document,
        paths: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        for term in &mut self.terms {
            term.resolve(doc, paths)?;
        }
        Ok(())
    }
    fn branch(&self, kind: &str, engine: &str) -> ServiceBranch {
        let mut b = ServiceBranch {
            source: self.source.clone(),
            rule: self.rule.clone(),
            checks: vec![],
            conflicts: vec![],
            unresolved: vec![],
            links: vec![],
        };
        for term in &self.terms {
            let prefix = if term.negated { "NOT " } else { "" };
            if term.kind == Kind::Qualifier {
                let c = Condition {
                    key: term.key.clone(),
                    value: term.value.clone(),
                    negated: term.negated,
                };
                let label = condition_label(&c);
                match c.check(kind, engine) {
                    Some(true) => b.checks.push(label),
                    Some(false) => b.conflicts.push(label),
                    None => b.unresolved.push(label),
                }
            } else {
                let label = match term.kind {
                    Kind::Dtc => format!("{} {}", term.key, term.value),
                    Kind::Expression => format!("{} ({} links)", term.key, term.links.len()),
                    _ => term.key.clone(),
                };
                b.unresolved.push(format!("{prefix}{label}"));
                b.links
                    .extend(term.links.iter().map(|l| format!("{prefix}{l}")));
            }
        }
        b
    }
}

impl ServiceBranch {
    fn matches(&self, q: &str) -> bool {
        std::iter::once(&self.rule)
            .chain(&self.checks)
            .chain(&self.conflicts)
            .chain(&self.unresolved)
            .chain(&self.links)
            .any(|s| s.to_ascii_lowercase().contains(q))
    }
}

#[uniffi::export]
impl Sdd {
    pub fn has_service_rules(&self) -> bool {
        !self.service_rules.is_empty()
    }
    pub fn service_evidence(
        &self,
        year: u16,
        engine: String,
        query: String,
    ) -> Vec<ServiceEvidence> {
        let Some((groups, kind)) = applicable(year, &engine) else {
            return vec![];
        };
        let q = super::services::normalize(&query);
        let exact_id = q.len() == 5 && q.bytes().all(|b| b.is_ascii_digit());
        self.services
            .iter()
            .filter(|r| groups.contains(&r.group.as_str()) && (!exact_id || r.procedure_id == q))
            .filter_map(|r| {
                let branches = self
                    .service_rules
                    .iter()
                    .filter(|b| b.group == r.group && b.procedure_id == r.procedure_id)
                    .map(|b| b.branch(kind, &engine))
                    .collect::<Vec<_>>();
                (r.matches(&q) || branches.iter().any(|b| b.matches(&q))).then(|| ServiceEvidence {
                    reference: r.clone(),
                    branches,
                })
            })
            .collect()
    }
}

#[cfg(test)]
pub(super) fn verify(db: &Sdd) {
    assert!(db.has_service_rules());
    assert_eq!(db.service_rules.len(), 573);
    let terms = db
        .service_rules
        .iter()
        .flat_map(|b| &b.terms)
        .collect::<Vec<_>>();
    assert_eq!(terms.len(), 1178);
    assert_eq!(terms.iter().map(|t| t.links.len()).sum::<usize>(), 1539);
    let diesel = |year, q: &str| db.service_evidence(year, "3.6 TDV8".into(), q.into());
    assert_eq!(diesel(2008, "").len(), 55);
    assert!(diesel(2008, "C1A03-1C").is_empty());
    assert!(
        diesel(2010, "C1A03-1C")
            .iter()
            .any(|e| e.reference.procedure_id == "66030")
    );
    assert!(
        diesel(2008, "73700")[0]
            .branches
            .iter()
            .all(|b| !b.conflicts.is_empty())
    );
    assert!(
        diesel(2008, "64310")[0]
            .branches
            .iter()
            .all(|b| !b.checks.is_empty() && b.unresolved.len() >= 2)
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    const RULE: &str = r#"<FORD-SYMPTOM-MAP-RULE id="test" xmlns:xlink="http://www.w3.org/1999/xlink">
    <PAGMCP-SERVICEFN-CANDIDATE id="99999"/>
    <FORD-SYMPTOM-MAP-TERM not="true"><symptom><STRING-TEST-TACTIC>
      <VDATA-QUALIFIER id="CM_TYPE"/><string2>V8DIESEL</string2>
    </STRING-TEST-TACTIC></symptom></FORD-SYMPTOM-MAP-TERM>
    <FORD-SYMPTOM-MAP-TERM><symptom><STRING-TEST-TACTIC>
      <VDATA-QUALIFIER id="CM_QUAL_NOT_RESTRICTED"/><string2>TRUE</string2>
    </STRING-TEST-TACTIC></symptom></FORD-SYMPTOM-MAP-TERM>
    <FORD-SYMPTOM-MAP-TERM><symptom xlink:href="../Expressions/example/Expression.xml#test%20links"/></FORD-SYMPTOM-MAP-TERM>
    <FORD-SYMPTOM-MAP-TERM not="true"><symptom><VDATA-DTC moduleId="EX" id="P0001" failureCode="0"/></symptom></FORD-SYMPTOM-MAP-TERM>
    </FORD-SYMPTOM-MAP-RULE>"#;
    const EXP: &str = r#"<EXPRESSION xmlns:xlink="http://www.w3.org/1999/xlink" id="test links">
      <AND><SHORTCUT id="5" xlink:href="SymptomList.xml#SymptomList/7/9"/></AND>
      <AND><VDATA-DTC moduleId="EX" id="P0001"/></AND>
      <AND><VDATA-DTC moduleId="EX" id="P0001" failureCode="28"/></AND>
    </EXPRESSION>"#;
    fn parse(rule: &str, exp: &str) -> Result<ServiceRule, String> {
        let doc = Document::parse(rule).unwrap();
        let entry = one(doc.root(), "PAGMCP-SERVICEFN-CANDIDATE")?;
        let mut b = ServiceRule::parse("MY07", "example", "99999", entry)?;
        b.resolve(
            &Document::parse(exp).unwrap(),
            &BTreeMap::from([("/7/9".into(), "Example › Symptom".into())]),
        )?;
        Ok(b)
    }
    #[test]
    fn service_engine_negation_suffix_and_link_search() {
        let mut db = Sdd::invalid(String::new());
        db.services.push(ServiceReference {
            group: "MY07".into(),
            procedure_id: "99999".into(),
            title: "Inspection".into(),
            sources: vec!["example".into()],
            candidate_count: 1,
        });
        let query =
            |db: &Sdd, year, q: &str| db.service_evidence(year, "3.6 TDV8".into(), q.into());
        assert!(!db.has_service_rules());
        assert!(query(&db, 2008, "999")[0].branches.is_empty());
        db.service_rules.push(parse(RULE, EXP).unwrap());
        for q in [
            "",
            "99999",
            "inspection",
            "Example",
            "Symptom",
            " P0001-1c ",
            "CM_TYPE",
            "EX P0001-00",
        ] {
            let result = query(&db, 2008, q);
            assert_eq!(result.len(), 1);
            let b = &result[0].branches[0];
            assert_eq!(b.conflicts, ["Excludes V8 diesel · CM_TYPE ≠ V8DIESEL"]);
            assert!(b.checks.is_empty());
            assert_eq!(
                b.unresolved,
                [
                    "Unrestricted SDD session · CM_QUAL_NOT_RESTRICTED = TRUE",
                    "test links (3 links)",
                    "NOT EX P0001-00"
                ]
            );
            assert_eq!(
                b.links,
                [
                    "SymptomList/7/9 · Example › Symptom",
                    "EX P0001",
                    "EX P0001-1C",
                    "NOT EX P0001-00"
                ]
            );
        }
        let petrol = db.service_evidence(2008, "4.2 V8 SC".into(), "".into());
        assert_eq!(
            petrol[0].branches[0].checks,
            ["Excludes V8 diesel · CM_TYPE ≠ V8DIESEL"]
        );
        assert!(petrol[0].branches[0].conflicts.is_empty());
        assert_eq!(query(&db, 2008, "v8 diesel").len(), 1);
        assert!(query(&db, 2008, "P0001-FF").is_empty());
        assert!(query(&db, 2010, "99999").is_empty());
        assert!(query(&db, 2006, "99999").is_empty());
    }
    #[test]
    fn reject_ambiguous_or_incomplete_service_links() {
        for xml in [
            EXP.replace("/7/9", "/7/1"),
            EXP.replace("test links", "test"),
            EXP.replace("28", "256"),
            EXP.replace("</AND>", "<OTHER/></AND>"),
            EXP.replace("SHORTCUT", "OTHER"),
            format!("<set>{EXP}{EXP}</set>"),
        ] {
            assert!(parse(RULE, &xml).is_err());
        }
        for bad in [
            RULE.replace("true", "maybe"),
            RULE.replace("VDATA-QUALIFIER", "other"),
            RULE.replace("VDATA-DTC", "other"),
            RULE.replace("test%20links", "%FF"),
            RULE.replace("<string2>", "<string2>two</string2><string2>"),
        ] {
            assert!(parse(&bad, EXP).is_err());
        }
    }
}
