"""Optional offline check of the L322 media table against SDD 169 and jlr-scanner.

Only module filenames are used from L322_201000. A newline-separated list
of basenames works in place of that directory. No adapter access.
"""

import argparse
import json
from pathlib import Path
import re
import xml.etree.ElementTree as ET


# Search terms for SDD's global mnemonic list, which can have several
# descriptions for one address. Check the L322 filenames independently.
MODULES = {
    "ACM": "audio front",
    "AAM": "amplifier",
    "APIM": "accessory protocol",
    "DABM": "digital audio broadcast",
    "DACMC": "digital audio control module c",
    "FEM": "front entertainment",
    "REM": "rear entertainment",
    "SRM": "satellite audio",
    "TEL": "telephone",
    "TVM": "television",
    "CDP": "cd player",
}


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def check_sdd(xml, files):
    root = ET.parse(xml)
    years = root.findall("./Vehicles/Vehicle/Name[@id='L322']/ModelYear")
    widths = {y.get("id"): y.findtext("AddressingType") for y in years}
    require(widths == {"Pre MY10": "29bit", "Post MY10": "11bit"}, "Check L322 addressing")
    names = ({p.name for p in files.iterdir()} if files.is_dir()
             else set(files.read_text().splitlines()))
    modules = root.findall("./Modules/Module")
    expected = {}
    for family, phrase in MODULES.items():
        require(f"{family}.exml" in names, f"{family} missing from L322_201000")
        matches = {int(m.findtext("Mnemonic"), 16) for m in modules
                   if phrase in m.findtext("Description").lower()}
        addresses = [addr for addr in matches if 0xFF < addr <= 0x7FF]
        require(len(addresses) == 1, f"{family} ambiguous in SDD: {addresses}")
        tx = addresses[0]
        # ADR-0039 describes the +8 convention. It remains a hypothesis on L322.
        expected[family] = (tx, tx + 8)
    return expected


def check_table(expected):
    source = Path(__file__).resolve().parents[1] / "src/wire/media.rs"
    tuples = re.findall(
        r'^\s*\(\s*(0x[\da-fA-F]+),\s*(0x[\da-fA-F]+),\s*"([A-Z]+)"\s*\)',
        source.read_text(), re.MULTILINE,
    )
    actual = [(name, (int(tx, 16), int(rx, 16))) for tx, rx, name in tuples]
    require(actual == list(expected.items()), f"Check media scan order and IDs: {actual} vs {expected}")


def check_routes(path):
    records = [r for r in json.loads(path.read_text())["records"]
               if "L322" in r["applicability"]["vehicle_program"]["values"]]
    require(len(records) == 2, "Expected two L322 route facts")
    for row in records:
        require(row["entity"] == {"kind": "network_route", "id": "SUB_MOST"}
                and row["validation_state"] == "source_backed", "Check SUB_MOST provenance")
        require(row["applicability"]["model_year"] == {
            "state": "range", "model_year_from": 2010, "model_year_to": 2012
        }, "Check L322 years")
    values = [r["value"] for r in records]
    require({"kind": "network_route", "logical_name": "SUB_MOST", "connector": "J1962",
             "pins": [3, 11], "bitrate_bps": 125000} in values, "Check DLC pins and bitrate")
    require({"kind": "backend_route", "backend": "mongoose-jlr", "route_id": "ms-can"}
            in values, "Check adapter route")


def check_discovery(path, expected):
    session = json.loads(path.read_text())
    meta = session["metadata"]
    require(session["fixture_class"] == "captured" and meta["vehicle_program"] == "L319"
            and meta["model_year"] == 2010, "Expected a 2010 Discovery 4 capture")
    reads = [r for r in session["exchanges"] if r["kind"] == "read_fault_codes"
             and (r["logical_bus"] == "SUB_MOST" or r["ecu_family"] == "ACM")]
    require([r["ecu_family"] for r in reads] == [n for n in expected if n != "CDP"],
            "Check Discovery 4 module list")
    for row in reads:
        family = row["ecu_family"]
        pair = int(row["request_id"], 16), int(row["response_id"], 16)
        require(pair == expected[family] and row["route"] == "ms-can"
                and row["logical_bus"] == ("CAN_MS" if family == "ACM" else "SUB_MOST")
                and row["request"] == "19 02 AF", f"Check {family} fault read")
        if family in {"ACM", "AAM", "APIM", "FEM", "TEL"}:
            require(row["outcome"] == "ANSWERED" and row["response"].startswith("59 02 "),
                    f"Missing {family} fault reply")
        else:
            require(row["outcome"] == "NO_RESPONSE_FROM_ECU" and row["response"] is None,
                    f"Unexpected {family} reply")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("xml", type=Path, help="CANLinkMonitorData.xml")
    parser.add_argument("files", type=Path, help="L322_201000 directory or filename list")
    parser.add_argument("routes", type=Path, help="mongoose_jlr_network_addressed_routes.json")
    parser.add_argument("session", type=Path, help="l319_my10_fault_code_pass_and_clear_2026-12-03.json")
    args = parser.parse_args()
    pairs = check_sdd(args.xml, args.files)
    check_table(pairs)
    check_routes(args.routes)
    check_discovery(args.session, pairs)
    print("11 SDD candidates agree. Discovery 4 answered at ACM and four media modules.")
    print("Five silent, CDP absent from the sample. No L322 or VIN-read validation.")
