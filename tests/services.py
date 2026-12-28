"""Check service lookups against a private SDD index and any older verified indexes."""

import json
from pathlib import Path
import subprocess
import sys


def check_evidence(call, profile, expected):
    offset = 0
    entries = []
    while True:
        page = call("list_services", **dict(profile, offset=offset), query="", evidence=True)
        assert page["total"] == len(expected)
        assert 1 <= len(page["entries"]) <= 5
        for item in page["entries"]:
            ref = item["reference"]
            entries.append(ref)
            assert len(item["branches"]) == ref["candidate_count"]
            assert {b["source"] for b in item["branches"]} == set(ref["sources"])
        if page["next_offset"] is None:
            break
        offset = page["next_offset"]
        assert offset == len(entries) < len(expected)
    assert entries == expected


def check_conditions(call, profile):
    def evidence(query, **args):
        return call("list_services", **dict(profile, **args), query=query, evidence=True)["entries"]

    for engine, match in [("3.6 TDV8", True), ("4.2 V8 SC", False)]:
        heater, = evidence("64310", engine=engine)
        assert heater["reference"]["procedure_id"] == "64310"
        assert len(heater["branches"]) == 2
        for branch in heater["branches"]:
            assert bool(branch["checks"]) is match
            assert bool(branch["conflicts"]) is not match
            assert len(branch["unresolved"]) >= 2  # Equipment and session status.
    code = "C1A03-1C"
    height, = evidence("66030", year=2010)
    assert height in evidence(code, year=2010)
    assert any(code in link for b in height["branches"] for link in b["links"])
    assert not evidence(code)  # Do not import MY10 diagnostic links into MY07.
    assert not evidence("66030", offset=1)
    for query in ("x" * 161, "µ" * 81, "height\n"):
        call("list_services", **profile, query=query, evidence=True, rejected=True)
    for extra in [dict(execute=True), dict(engine="5.0 V8"), dict(offset=-1)]:
        call("list_services", **dict(profile, **extra), query="", evidence=True, rejected=True)


def check(helper, path, require_services=False):
    index = json.loads(Path(path).read_bytes()) if path else {}
    enabled = bool(index.get("services"))
    rules = bool(index.get("service_rules"))
    assert enabled or not require_services
    args = [helper] + (["--sdd", path] if path else [])
    process = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    sequence = 0

    def rpc(method, params, notify=False):
        nonlocal sequence
        message = dict(jsonrpc="2.0", method=method, params=params)
        if not notify:
            sequence += 1
            message["id"] = sequence
        print(json.dumps(message), file=process.stdin, flush=True)
        if not notify:
            result = json.loads(process.stdout.readline())
            assert result["id"] == sequence
            return result

    def call(name, rejected=False, **args):
        reply = rpc("tools/call", dict(name=name, arguments=args))
        if rejected:
            assert "error" in reply or reply.get("result", {}).get("isError")
            return
        assert not reply["result"].get("isError")
        return json.loads(reply["result"]["content"][0]["text"])

    try:
        rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={},
                               clientInfo=dict(name="rr-service-check", version="1")))
        rpc("notifications/initialized", {}, notify=True)
        coverage = call("coverage")
        assert coverage["service_library"] is enabled
        assert coverage["service_rules"] is rules
        assert coverage["sdd169"] == bool(path)
        profile = dict(year=2008, engine="3.6 TDV8", offset=0)
        if not rules:
            call("list_services", rejected=True, **profile, query="66030", evidence=True)
        if not enabled:
            call("list_services", rejected=True, **profile, query="")
            return

        all_rows = index["services"]
        assert len(all_rows) == 212
        for year, engine, groups, count in [
            (2004, "3.0 Td6", ["MY04_5"], 4),
            (2006, "4.2 V8 SC", ["MY06", "MY07"], 100),
            (2008, "3.6 TDV8", ["MY07"], 55),
            (2012, "4.4 TDV8", ["MY10"], 108),
        ]:
            entries = []
            for offset in range(0, count + 50, 50):
                result = call("list_services", year=year, engine=engine, offset=offset, query="")
                assert bool(result["breakpoint_note"]) == (year in (2004, 2006))
                assert result["total"] == count and len(result["entries"]) <= 50
                entries.extend(result["entries"])
            assert entries == [row for row in all_rows if row["group"] in groups]
            if rules:
                check_evidence(call, dict(year=year, engine=engine), entries)

        for q in ["66030", " heIGHT CALIBRation ", "SERVFUNCs_Rules"]:
            rows = call("list_services", **profile, query=q)["entries"]
            assert any(r["procedure_id"] == "66030" and r["candidate_count"] == 4 for r in rows)
        assert not call("list_services", **profile, query="73510")["entries"]
        call("list_services", year=2003, engine="3.0 Td6", offset=0, query="", rejected=True)
        call("list_services", year=2008, engine="5.0 V8", offset=0, query="", rejected=True)
        call("list_services", **profile, query="", execute=True, rejected=True)
        call("list_services", **profile, query="", evidence="true", rejected=True)
        assert call("list_services", **profile, query="", evidence=False) == call(
            "list_services", **profile, query="")
        if rules:
            check_conditions(call, profile)
    finally:
        process.stdin.close()
        assert process.wait(timeout=10) == 0


if __name__ == "__main__":
    if len(sys.argv) < 3:
        raise SystemExit("usage: services.py helper service-index.json [old-index.json ...]")
    check(sys.argv[1], None)
    check(sys.argv[1], sys.argv[2], require_services=True)
    for path in sys.argv[3:]:
        check(sys.argv[1], path)
    print("Verified service metadata, available rule evidence, pagination and read-only access")
