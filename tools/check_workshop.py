"""Cross-check a private SDD 169 export against the extracted English rds-dtc-help directory.

Usage: python3 tools/check_workshop.py /path/to/rds-dtc-help /path/to/private-index.json
Only counts and mismatched positions are printed. Neither input is modified.
"""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import xml.etree.ElementTree as ET


def profile(node):
    if node.get("model") != "L322" or not node.get("year"):
        return None
    if not len(node):
        return node.get("year"), ""
    if (len(node) == 1 and node[0].tag == "qual"
            and node[0].get("type") == "TYPE" and node[0].get("value")):
        return node.get("year"), node[0].get("value")
    return None


def keyed(nodes, attribute):
    result = {}
    for item in nodes:
        key = item.attrib[attribute]
        if key in result:
            raise ValueError(f"Duplicate {item.tag} key within one file")
        result[key] = item
    return result


def file_screens(root, counts):
    # All IDs and words must come from this same English document.
    if root.find("language").get("isoCode") != "en":
        raise ValueError("Expected the English DTC help directory")
    words = keyed(root.iter("mnemonic"), "name")
    pages = keyed(root.iter("helpScreen"), "id")
    links = defaultdict(list)
    # Count every same-year offer, including those with unknown conditions.
    offers = defaultdict(list)
    for name in root.iter("helpScreenDataName"):
        for selection in name.findall("helpScreenSelection"):
            for qualifier in selection.findall("helpScreenQualifier"):
                if qualifier.get("model") == "L322":
                    offers[name.get("id"), qualifier.get("year")].append(
                        (name.get("name"), qualifier, selection.get("helpScreenId")))
                key = profile(qualifier)
                if key:
                    links[name.attrib["id"], key].append(selection.attrib["helpScreenId"])

    for selection in root.iter("dtcDescriptionSelection"):
        code = root.findtext("dtcCode").strip()
        if "faultType" in selection.attrib:
            code += "-%02X" % int(selection.attrib["faultType"])
        for qualifier in selection.findall("dtcQualifier"):
            key = profile(qualifier)
            if not key:
                continue
            counts["definitions"] += 1
            for field, kind in (("faultTypeHelpScreenDataNameId", "fault type"),
                                ("helpScreenDataNameId", "base")):
                if field not in selection.attrib:
                    continue
                ids = links[selection.get(field), key]
                if len(ids) != 1:
                    counts["ambiguous" if ids else "unmatched"] += 1
                    if ids or not key[1] or kind != "fault type" or "-" not in code:
                        continue
                    choices = offers[selection.get(field), key[0]]
                    if len(choices) != 1:
                        continue
                    name, row, page_id = choices[0]
                    base, suffix = code.rsplit("-", 1)
                    if len(row) or name != f"FLT_TYPE_{suffix}_DTC_{base}_{qualifier.attrib['module']}_HLP":
                        continue
                    ids = [page_id]
                    kind = "general fault type"
                page = pages.get(ids[0])
                if page is None:
                    if kind != "general fault type":
                        counts["missing"] += 1
                    continue
                lines = []
                for item in page:
                    if item.tag != "helpScreenItem" or len(item):
                        raise ValueError("Unexpected content in a linked screen")
                    ref = item.attrib["mnemonicName"]
                    label = words[ref]
                    if len(label):
                        raise ValueError("Unexpected mixed content in a linked line")
                    text = (label.text or "").strip()
                    if ref == "empty$I" and not text:
                        continue
                    if not text:
                        raise ValueError("Unexpected blank line")
                    folded = text.lower()
                    lines.append(dict(reference=ref, text=text,
                                      logger="datalogger" in folded or "data logger" in folded))
                if not lines:
                    if kind != "general fault type":
                        counts["spacers" if len(page) else "empty"] += 1
                    continue
                # Preserve the order and all repetitions, including conditional branches.
                yield dict(group=key[0], engine=key[1], module=qualifier.attrib["module"],
                           code=code, link=kind, screen_id=ids[0], lines=lines)


def screens(folder):
    """Return all nonempty exact matches from the English SDD 169 help XMLs."""
    counts = Counter()
    result = []
    for path in sorted(folder.glob("rdsDtcHelp*.xml")):
        data = path.read_bytes()
        if b"L322" not in data:
            continue
        root = ET.fromstring(data)
        if root.tag == "dtcHelp":
            counts["files"] += 1
            result.extend(file_screens(root, counts))
    expected = dict(files=2994, definitions=11524, unmatched=5460, ambiguous=119,
                    missing=108, empty=6747, spacers=73)
    if counts != expected:
        raise ValueError(f"Unexpected SDD 169 XML coverage: {dict(counts)}")
    result.sort(key=lambda x: (x["code"], x["module"], x["group"], x["engine"]))
    return result


def check(records, exported):
    if not isinstance(exported, list) or len(exported) != len(records):
        raise ValueError(f"Expected {len(records)} workshop screens in the private index")
    for number, (a, b) in enumerate(zip(records, exported), 1):
        if a != b or any(type(line["logger"]) is not bool for line in b["lines"]):
            raise ValueError(f"Workshop screen {number} differs from the original XML")
    lines = sum(len(row["lines"]) for row in records)
    mentions = sum(line["logger"] for row in records for line in row["lines"])
    general = [row for row in records if row["link"] == "general fault type"]
    if (len(general), sum(len(row["lines"]) for row in general)) != (1440, 9602):
        raise ValueError("Unexpected general fault-type coverage")
    if (len(records), lines, mentions) != (9890, 80273, 399):
        raise ValueError("Unexpected SDD 169 screen or line counts")
    print(f"Matched {len(records)} screens, {lines} ordered lines and {mentions} logger references")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("index", type=Path)
    args = parser.parse_args()
    data = json.loads(args.index.read_bytes())
    check(screens(args.folder), data.get("workshop"))
