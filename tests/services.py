"""Check an MCP helper against a private SDD service cache and an optional older cache."""

import json
from pathlib import Path
import subprocess
import sys


def check(helper, path, enabled):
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
        assert coverage["sdd169"] == bool(path)
        profile = dict(year=2008, engine="3.6 TDV8", offset=0)
        if not enabled:
            call("list_services", rejected=True, **profile, query="")
            return

        all_rows = json.loads(Path(path).read_bytes())["services"]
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

        for q in ["66030", " heIGHT CALIBRation ", "SERVFUNCs_Rules"]:
            rows = call("list_services", **profile, query=q)["entries"]
            assert any(r["procedure_id"] == "66030" and r["candidate_count"] == 4 for r in rows)
        assert not call("list_services", **profile, query="73510")["entries"]
        call("list_services", year=2003, engine="3.0 Td6", offset=0, query="", rejected=True)
        call("list_services", year=2008, engine="5.0 V8", offset=0, query="", rejected=True)
        call("list_services", **profile, query="", execute=True, rejected=True)
    finally:
        process.stdin.close()
        assert process.wait(timeout=10) == 0


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4):
        raise SystemExit("usage: services.py helper service-index.json [old-index.json]")
    check(sys.argv[1], None, False)
    check(sys.argv[1], sys.argv[2], True)
    if len(sys.argv) == 4:
        check(sys.argv[1], sys.argv[3], False)
    print("Verified service metadata, pagination, profile checks and read-only access")
