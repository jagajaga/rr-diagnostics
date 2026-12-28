//! Ordered references in the operator's private, verified DTC help library.
//! A logger mention never becomes a diagnostic command or a data identifier.
use super::{Definition, Sdd, applicable, heater_alias};
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub(super) const GENERAL: &str = "general fault type";

#[derive(Clone, Debug, Serialize, Deserialize, uniffi::Record)]
pub struct WorkshopLine {
    pub reference: String,
    pub text: String,
    pub logger: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, uniffi::Record)]
pub struct WorkshopScreen {
    pub group: String,
    pub engine: String,
    pub module: String,
    pub code: String,
    pub link: String,
    pub screen_id: String,
    pub lines: Vec<WorkshopLine>,
}

// Retain headings, cautions and repeated items. A missing term could be a
// condition on the next step. Do not silently drop it and show the rest.
pub(super) fn lines(
    screen: Node<'_, '_>,
    words: &BTreeMap<Option<&str>, &str>,
) -> Option<Vec<WorkshopLine>> {
    let mut lines = vec![];
    for item in screen.children().filter(Node::is_element) {
        if !item.has_tag_name("helpScreenItem") {
            return None;
        }
        let name = item.attribute("mnemonicName")?;
        let text = *words.get(&Some(name))?;
        if name == "empty$I" && text.is_empty() {
            continue;
        }
        if name.is_empty() || text.is_empty() {
            return None;
        }
        let lower = text.to_ascii_lowercase();
        lines.push(WorkshopLine {
            reference: name.to_string(),
            text: text.to_string(),
            logger: lower.contains("datalogger") || lower.contains("data logger"),
        });
    }
    (!lines.is_empty()).then_some(lines)
}

impl Sdd {
    fn screens_for<'a>(&'a self, code: &'a str) -> impl Iterator<Item = &'a WorkshopScreen> {
        let start = self.workshop.partition_point(|s| s.code.as_str() < code);
        self.workshop[start..]
            .iter()
            .take_while(move |s| s.code == code)
    }
}

#[uniffi::export]
impl Sdd {
    pub fn has_general_workshop(&self) -> bool {
        self.verified && self.workshop.iter().any(|s| s.link == GENERAL)
    }

    pub fn has_workshop(&self) -> bool {
        self.verified && !self.workshop.is_empty()
    }

    pub fn workshop(
        &self,
        year: u16,
        engine: String,
        module: String,
        code: String,
    ) -> Vec<WorkshopScreen> {
        let Some((groups, kind)) = applicable(year, &engine) else {
            return vec![];
        };
        if !self.has_workshop() || module.len() > 32 || code.len() > 32 {
            return vec![];
        }
        // Keep the catalogue spelling of legacy local IDs. Only the exact
        // suffix qualifies. Never guess a fault type from a base DTC.
        let mut code = code.trim().to_ascii_uppercase();
        if code.starts_with("0X") {
            code.replace_range(1..2, "x");
        }
        self.screens_for(&code)
            .filter(|s| {
                s.module.eq_ignore_ascii_case(module.trim())
                    && groups.contains(&s.group.as_str())
                    && (s.engine.is_empty() || s.engine == kind)
            })
            .cloned()
            .collect()
    }

    // Search only within one applicable screen, including its exact definition.
    // Never combine a symptom from one screen with a condition from another.
    pub fn search_workshop(
        &self,
        year: u16,
        engine: String,
        query: String,
        logger_only: bool,
    ) -> Vec<Definition> {
        let Some((groups, kind)) = applicable(year, &engine) else {
            return vec![];
        };
        if !self.has_workshop() || query.len() > 160 {
            return vec![];
        }
        let query = query.to_ascii_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        let mut results: Vec<Definition> = vec![];
        for d in &self.entries {
            if !groups.contains(&d.group.as_str()) || (!d.engine.is_empty() && d.engine != kind) {
                continue;
            }
            if results.last().is_some_and(|last| {
                last.code == d.code
                    && last.module == d.module
                    && last.group == d.group
                    && last.engine == d.engine
            }) {
                continue;
            }
            if self.screens_for(&d.code).any(|s| {
                if s.module != d.module
                    || s.group != d.group
                    || s.engine != d.engine
                    || (logger_only && !s.lines.iter().any(|l| l.logger))
                {
                    return false;
                }
                if terms.is_empty() {
                    return true;
                }
                let mut text = format!("{} {} {}", s.module, s.code, d.description);
                for line in &s.lines {
                    text.push(' ');
                    text.push_str(&line.text);
                }
                text.make_ascii_lowercase();
                terms.iter().all(|term| {
                    text.contains(term)
                        || (s.module == "AHCM" && heater_alias(term))
                        || (s.module == "VDM" && s.group == "MY07" && *term == "abs")
                })
            }) {
                results.push(d.clone());
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdd::parse_help;

    const XML: &str = r#"<dtcHelp>
      <dtcCode>P0001</dtcCode><language isoCode="en"/>
      <dtcDescriptionSelection faultType="34" dtcDescriptionId="1" faultTypeHelpScreenDataNameId="F" helpScreenDataNameId="B">
        <dtcQualifier module="PCM" model="L322" year="MY07"><qual type="TYPE" value="V8DIESEL"/></dtcQualifier>
      </dtcDescriptionSelection>
      <dtcDescription id="1">Fixture</dtcDescription>
      <helpScreenDataName id="F">
        <helpScreenSelection helpScreenId="5">
          <helpScreenQualifier model="L322" year="MY07"><qual type="TYPE" value="V8DIESEL"/></helpScreenQualifier>
        </helpScreenSelection>
        <helpScreenSelection helpScreenId="6">
          <helpScreenQualifier model="L322" year="MY07"><qual type="TYPE" value="V8SC"/></helpScreenQualifier>
          <helpScreenQualifier model="L319" year="MY07"><qual type="TYPE" value="V8DIESEL"/></helpScreenQualifier>
          <helpScreenQualifier model="L322" year="MY07"/>
        </helpScreenSelection>
      </helpScreenDataName>
      <helpScreenDataName id="B">
        <helpScreenSelection helpScreenId="6">
          <helpScreenQualifier model="L322" year="MY07"><qual type="TYPE" value="V8DIESEL"/></helpScreenQualifier>
        </helpScreenSelection>
      </helpScreenDataName>
      <helpScreen id="5">
        <helpScreenItem mnemonicName="H_NOTE_1"/>
        <helpScreenItem mnemonicName="empty$I"/>
        <helpScreenItem mnemonicName="H_ACTION_8"/>
        <helpScreenItem mnemonicName="H_NOTE_1"/>
        <helpScreenItem mnemonicName="CHILD"/>
      </helpScreen>
      <helpScreen id="6"><helpScreenItem mnemonicName="H_CAUSE_4"/></helpScreen>
      <mnemonic name="H_NOTE_1"> Synthetic note </mnemonic>
      <mnemonic name="empty$I">  </mnemonic>
      <mnemonic name="H_ACTION_8"><![CDATA[Data Logger <field>]]></mnemonic>
      <mnemonic name="CHILD">DATALOGGER example</mnemonic>
      <mnemonic name="H_CAUSE_4">Synthetic cause</mnemonic>
    </dtcHelp>"#;

    fn fixture(text: &str) -> Sdd {
        let mut db = Sdd::invalid(String::new());
        parse_help(text, &mut db.entries, &mut db.workshop).unwrap();
        db.verified = true;
        db
    }
    fn lookup(db: &Sdd, code: &str) -> Vec<WorkshopScreen> {
        db.workshop(2008, "3.6 TDV8".into(), "pcm".into(), code.into())
    }

    #[test]
    fn exact_links_keep_warnings_and_order_without_changing_cause_lookup() {
        let mut db = fixture(XML);
        let rows = lookup(&db, "p0001-22");
        assert_eq!(rows.len(), 2);
        assert_eq!((&*rows[0].link, &*rows[0].screen_id), ("fault type", "5"));
        assert_eq!((&*rows[1].link, &*rows[1].screen_id), ("base", "6"));
        assert_eq!(
            rows[0]
                .lines
                .iter()
                .map(|line| (line.reference.as_str(), line.text.as_str(), line.logger))
                .collect::<Vec<_>>(),
            vec![
                ("H_NOTE_1", "Synthetic note", false),
                ("H_ACTION_8", "Data Logger <field>", true),
                ("H_NOTE_1", "Synthetic note", false),
                ("CHILD", "DATALOGGER example", true)
            ]
        );
        assert_eq!(db.entries[0].possible_causes, ["Synthetic cause"]);
        for code in ["P0001", "P0001-2", "P0001-21", "P0001-220", "P0001-22*", ""] {
            assert!(lookup(&db, code).is_empty());
        }
        for (year, engine, module) in [
            (2008, "4.2 V8 SC", "PCM"),
            (2010, "3.6 TDV8", "PCM"),
            (2008, "3.6 TDV8", "TCM"),
            (2003, "3.6 TDV8", "PCM"),
        ] {
            assert!(
                db.workshop(year, engine.into(), module.into(), "P0001-22".into())
                    .is_empty()
            );
        }
        db.verified = false;
        assert!(lookup(&db, "P0001-22").is_empty());
    }

    #[test]
    fn reject_damaged_or_ambiguous_screen_without_guessing_a_substitute() {
        for xml in [
            XML.replace("Synthetic note", " "),
            XML.replace("mnemonicName=\"H_NOTE_1\"", "mnemonicName=\"ABSENT\""),
            XML.replace("<helpScreenItem mnemonicName=\"CHILD\"/>", "<unsupported/>"),
            XML.replace(
                "<helpScreenItem mnemonicName=\"CHILD\"/>",
                "<helpScreenItem/>",
            ),
            XML.replace("helpScreenId=\"5\"", "helpScreenId=\"7\""),
            XML.replace("value=\"V8SC\"", "value=\"V8DIESEL\""),
            XML.replacen(
                "<helpScreenQualifier model=\"L322\" year=\"MY07\">",
                "<helpScreenQualifier model=\"L322\" year=\"MY10\">",
                1,
            ),
        ] {
            assert_ne!(xml, XML);
            let rows = lookup(&fixture(&xml), "P0001-22");
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].screen_id, "6");
        }
        for duplicate in [
            "<mnemonic name=\"H_NOTE_1\">Other</mnemonic>",
            "<helpScreen id=\"6\"/>",
        ] {
            let xml = XML.replace("</dtcHelp>", &format!("{duplicate}</dtcHelp>"));
            assert!(fixture(&xml).workshop.is_empty());
        }
    }

    #[test]
    fn search_requires_the_same_screen_and_profile() {
        let db = fixture(XML);
        let search =
            |q: &str, logger| db.search_workshop(2008, "3.6 TDV8".into(), q.into(), logger);
        for term in ["", "PCM", "p0001-22", "PCM fixture", "fIeLD  note"] {
            let hits = search(term, true);
            assert_eq!(hits.len(), 1, "{term}");
            assert_eq!(hits[0].code, "P0001-22");
        }
        assert_eq!(search("cause", false).len(), 1);
        assert!(search("cause", true).is_empty());
        assert!(search("note cause", false).is_empty());
        assert!(search("P0001-21", false).is_empty());
        assert!(
            db.search_workshop(2008, "4.2 V8 SC".into(), "note".into(), false)
                .is_empty()
        );
        assert!(
            db.search_workshop(2003, "3.6 TDV8".into(), "".into(), false)
                .is_empty()
        );
    }

    #[test]
    fn general_fault_type_requires_one_unconditional_offer_and_exact_name() {
        let start = XML.find(r#"<helpScreenDataName id="F">"#).unwrap();
        let end = XML.find(r#"<helpScreenDataName id="B">"#).unwrap();
        let mut xml = XML.to_owned();
        xml.replace_range(
            start..end,
            r#"<helpScreenDataName id="F" name="FLT_TYPE_22_DTC_P0001_PCM_HLP">
          <helpScreenSelection helpScreenId="5">
            <helpScreenQualifier model="L322" year="MY07"/>
            <helpScreenQualifier model="L319" year="MY07"/>
          </helpScreenSelection>
        </helpScreenDataName>"#,
        );
        let xml = xml.replace("H_NOTE_1", "H_CAUSE_9");
        let db = fixture(&xml);
        let pages = lookup(&db, "P0001-22");
        assert_eq!(pages.len(), 2);
        assert!(db.has_general_workshop());
        assert_eq!(pages[0].link, GENERAL);
        assert_eq!(pages[0].engine, "V8DIESEL");
        assert_eq!(db.entries[0].possible_causes, ["Synthetic cause"]);
        assert!(
            db.workshop(2008, "4.2 V8 SC".into(), "PCM".into(), "P0001-22".into())
                .is_empty()
        );
        let generic = r#"model="L322" year="MY07"/>"#;
        let other = r#"model="L319" year="MY07"/>"#;
        let equipment =
            r#"model="L322" year="MY07"><qual type="OPTION" value="x"/></helpScreenQualifier>"#;
        let petrol =
            r#"model="L322" year="MY07"><qual type="TYPE" value="V8SC"/></helpScreenQualifier>"#;
        for mutation in [
            xml.replace("TYPE_22_", "TYPE_21_"),
            xml.replace("DTC_P0001", "DTC_P0002"),
            xml.replace("_PCM_HLP", "_TCM_HLP"),
            xml.replace(other, generic),
            xml.replace(other, equipment),
            xml.replace(generic, r#"model="L322" year="MY06"/>"#),
            xml.replace(generic, petrol),
        ] {
            assert_ne!(mutation, xml);
            let changed = fixture(&mutation);
            assert!(!changed.has_general_workshop());
            let pages = lookup(&changed, "P0001-22");
            assert_eq!(pages.len(), 1);
            assert_eq!(pages[0].link, "base");
        }
    }

    #[test]
    fn legacy_ids_keep_leading_zeroes() {
        let xml = XML
            .replace("P0001", "0x000A")
            .replace("faultType=\"34\"", "")
            .replace("<qual type=\"TYPE\" value=\"V8DIESEL\"/>", "");
        let db = fixture(&xml);
        let rows = lookup(&db, "0X000a");
        // The F link now has multiple unqualified matches. Only B is usable.
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].code, "0x000A");
        assert_eq!(rows[0].link, "base");
        assert!(lookup(&db, "0x0A").is_empty());
    }
}
