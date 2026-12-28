"""Cross-check a private SDD 169 index against the extracted English service XML.

Usage: python3 tools/check_service_rules.py /path/to/extracted /path/to/private-index.json
Both inputs stay local and unchanged. Only counts and mismatch positions are printed.
"""
import argparse
from collections import defaultdict
import json
from pathlib import Path
from urllib.parse import unquote
import xml.etree.ElementTree as ET


HREF = "{http://www.w3.org/1999/xlink}href"
# Catalogue group, XML folder suffix, matched services, branches, terms, links.
GROUPS = (
    ("MY04_5", "04_50", 4, 12, 22, 26),
    ("MY06", "06_00", 45, 109, 220, 236),
    ("MY07", "07_00", 55, 142, 265, 268),
    ("MY10", "10_00", 108, 310, 671, 1009),
)


def taxonomy(english):
    common = english / "gradex/Common"
    path = common / "Symptom_List/SymptomList.xml"
    if not path.exists():
        path = common / "Symptom List/SymptomList.xml"
    labels = {}

    def visit(parent, prefix, names):
        for item in parent.findall("TAXONOMY-ITEM"):
            key = prefix + "/" + item.attrib["id"]
            parts = names + [item.findtext("Properties/name").strip()]
            if key in labels or not parts[-1]:
                raise ValueError("Duplicate or unnamed English symptom")
            labels[key] = key + " · " + " › ".join(parts)
            visit(item, key, parts)

    visit(ET.parse(path).find("TAXONOMY-SET"), "SymptomList", [])
    if len(labels) != 2010:
        raise ValueError("Incomplete English symptom taxonomy")
    return labels


def target(node):
    file, fragment = node.attrib[HREF].split("#")
    return Path(file).name.lower(), unquote(fragment, errors="strict")


def fault(item):
    code = item.attrib["id"]
    if "failureCode" in item.attrib:
        code += "-%02X" % int(item.attrib["failureCode"])
    return item.attrib["moduleId"], code


def expand(expression, labels):
    # The referenced expressions have a single leaf per AND row in this edition.
    links = []
    for row in expression:
        if row.tag != "AND" or len(row) != 1:
            raise ValueError("Unexpected expression row")
        leaf = row[0]
        if leaf.tag == "VDATA-DTC":
            links.append(" ".join(fault(leaf)))
        elif leaf.tag == "SHORTCUT":
            # The shortcut ID may differ from the last component of the path.
            file, path = target(leaf)
            if file != "symptomlist.xml":
                raise ValueError("Unexpected shortcut destination")
            links.append(labels[path])
        else:
            raise ValueError("Unsupported expression leaf")
    return links


def condition(term, expressions, labels):
    symptom = term.find("Properties/symptom")
    value = ""
    links = []
    if HREF in symptom.attrib and len(symptom) == 0:
        file, key = target(symptom)
        if file == "expression.xml":
            kind = "expression"
            links = expand(expressions[key], labels)
        elif file == "symptomlist.xml":
            kind = "symptom"
            links = [labels[key]]
        elif file == "globals.xml":
            kind = "global"
        else:
            raise ValueError("Unsupported service reference")
    elif len(symptom) == 1 and symptom[0].tag == "STRING-TEST-TACTIC":
        kind = "qualifier"
        properties = symptom[0].find("Properties")
        key = properties.find("string1/VDATA-QUALIFIER").attrib["id"]
        value = properties.findtext("string2")
    elif len(symptom) == 1 and symptom[0].tag == "VDATA-DTC":
        kind = "dtc"
        key, value = fault(symptom[0])
        links = [key + " " + value]
    else:
        raise ValueError("Unsupported condition")
    if term.get("not") not in (None, "true"):
        raise ValueError("Unexpected polarity")
    return dict(kind=kind, key=key, value=value, negated="not" in term.attrib, links=links)


def records(folder):
    english = folder / "COMMON_SDD_DATA_RULES_LANG_EN"
    gradex = folder / "COMMON_SDD_DATA_RULES_SDD_BASE/data/gradex"
    labels = taxonomy(english)
    services, rules = [], []
    for group, suffix, total, branches, terms, links in GROUPS:
        model = "L322_MY" + suffix
        book = ET.parse(english / "odyssey-deliverable" / (model + ".xml"))
        titles = {n.attrib["proc-uid"]: n.attrib["title"].strip()
                  for n in book.iter("pagmcp-servicefn-procref")}
        if len(titles) != 441:
            raise ValueError("Incomplete service catalogue")
        table = ET.parse(gradex / "Common/Expressions" / model / "EXPRESSION.xml")
        expressions = {n.attrib["id"]: n for n in table.iter("EXPRESSION")}
        sources = defaultdict(list)
        rows = []
        for path in sorted((gradex / model).glob("*/recommendations/*.xml")):
            source = path.parent.parent.name
            for rule in ET.parse(path).findall("FORD-SYMPTOM-MAP-RULE"):
                candidate = rule.find("Properties/candidate/PAGMCP-SERVICEFN-CANDIDATE")
                if candidate is None:
                    continue
                uid = candidate.find("Properties/procref").attrib["proc-uid-ref"]
                if uid != candidate.attrib["id"]:
                    raise ValueError("Procedure ID differs from the candidate")
                if uid not in titles:
                    continue
                sources[uid].append(source)
                predicates = [condition(t, expressions, labels)
                              for t in rule.findall("FORD-SYMPTOM-MAP-TERM")]
                rows.append(dict(group=group, procedure_id=uid, source=source,
                                 rule=rule.attrib["id"], terms=predicates))

        ordered = [term for row in rows for term in row["terms"]]
        counts = len(sources), len(rows), len(ordered), sum(len(t["links"]) for t in ordered)
        if counts != (total, branches, terms, links):
            raise ValueError(f"Unexpected {group} XML coverage {counts}")
        for uid, files in sources.items():
            services.append(dict(group=group, procedure_id=uid, title=titles[uid],
                                 candidate_count=len(files), sources=sorted(set(files))))
        rules.extend(rows)
    return services, rules


def compare(name, expected, actual, keys):
    if not isinstance(actual, list) or len(actual) != len(expected):
        raise ValueError(f"Expected {len(expected)} {name} rows")
    # Ignore top-level row order only. Compare every repeated term and link in order.
    def key(record):
        return tuple(record[k] for k in keys)

    for number, (a, b) in enumerate(zip(sorted(expected, key=key), sorted(actual, key=key)), 1):
        if a != b or any(type(t["negated"]) is not bool for t in b.get("terms", [])):
            raise ValueError(f"{name} row {number} differs from the original XML")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("index", type=Path)
    args = parser.parse_args()
    data = json.loads(args.index.read_bytes())
    services, rules = records(args.folder)
    keys = ("group", "procedure_id")
    compare("services", services, data.get("services"), keys)
    compare("service_rules", rules, data.get("service_rules"), keys + ("source", "rule"))
    terms = [t for row in rules for t in row["terms"]]
    print(f"Matched {len(services)} services, {len(rules)} branches, {len(terms)} terms "
          f"and {sum(len(t['links']) for t in terms)} ordered links")
