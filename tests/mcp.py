"""Exercise the actual packaged stdio executable without a network or vehicle."""
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

helper = sys.argv[1] if len(sys.argv)>1 else 'out/RRDiagnostics.app/Contents/Helpers/rr-mcp'
fixture = Path('tests/sample.log')
index = os.getenv('RR_SDD_TEST_INDEX')
args = [helper, '--capture', str(fixture)] + (['--sdd', index] if index else [])
counter = 0


def rpc(method, params, notification=False):
    global counter
    counter += 1
    msg = dict(jsonrpc='2.0', method=method, params=params)
    if not notification:
        msg['id'] = counter
    print(json.dumps(msg), file=proc.stdin, flush=True)
    if not notification:
        row = json.loads(proc.stdout.readline())
        assert row['id'] == counter
        return row


def call(name, **args):
    row = rpc('tools/call', dict(name=name, arguments=args))
    assert 'result' in row and not row['result'].get('isError'), row
    return row['result']['content'][0]['text']


def rejected(name, **args):
    row = rpc('tools/call', dict(name=name, arguments=args))
    assert 'error' in row or row.get('result', {}).get('isError'), f"Unexpected success for {name}"


def check_tdv8_networks():
    # Synthetic replies only. A second rail pressure value exercises the two
    # possible reference types independently, without picking one for a car.
    masks = [(0, "000B0011"), (0x20, "A0000001"), (0x40, "40000080")]
    values = [(13, "00"), (15, "5E"), (16, "08F2"), (28, "06"), (33, "0000"),
              (35, "0895"), (66, "33A5"), (89, "0895")]
    header = Path("tests/fixtures/obd29.log").read_text().splitlines()[0]
    rows = [header]
    for i, (pid, data) in enumerate(masks + values + masks[::-1], 1):
        wire = f"{2+len(data)//2:02X}41{pid:02X}{data}".ljust(16, "A")
        rows.append(f"({i}.000000) hs0 18DAF110#{wire}")
    log = "\n".join(rows) + "\n"
    report = json.loads(call("analyze_capture", log=log))["obd29"]
    source = "hs0 18DAF110"
    assert report["support_masks"] == {source: {f"{p:02X}":v for p,v in masks}}
    assert report["compliance"][source]["code"] == "06"
    assert "EOBD" in report["compliance"][source]["description"]
    assert {s["signal"]:s["value"] for s in report["samples"]} == {
        "Speed km/h":0, "Intake air °C":54, "MAF g/s (default scale)":22.9,
        "Distance with MIL km":0, "Fuel rail gauge kPa":21970, "Voltage V":13.221,
        "Fuel rail absolute kPa":21970,
    }
    assert "obd29" not in json.loads(call("analyze_capture", log=log.replace("40000080","40000081",1)))
    faults = "(1) hs0 18DAF110#075902AFC1558708\n(2) ms0 18DAF180#075902FFC1558709\n"
    group, = json.loads(call("analyze_capture", log=faults))["shared_network_faults"]["codes"]
    assert group["code"] == "U0155-87" and group["source_count"] == 2
    assert [s["records"][0]["status"] for s in group["sources"]] == [8,9]
    assert "shared_network_faults" not in json.loads(call("analyze_capture", log=faults.replace("C15587","C15500",1)))


def check_ibus_observations():
    global proc
    def frame(text):
        # Fabricated observation stream, never used for transmission.
        b = bytearray([0x80,len(text)+3,0xE7,0x24]) + text.encode("ascii")
        check = 0
        for v in b:
            check ^= v
        return (b + bytes([check])).hex()
    labels = ["", "ONE", "TWO", "SIX", "ONE"]
    times = ["11:58PM", "11:59PM", "12:00AM", "12:01AM", "12:02AM"]
    observations = [dict(seconds=i, label=v) for i,v in enumerate(labels,1)]
    clock = [dict(seconds=i, hhmm=t) for i,t in enumerate(["23:58","23:59","00:00","00:01","00:02"],1)]
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "timed-ibus.log"
        path.write_text("".join(f"({i}) ibus {frame((label or '   ') + t)}\n"
                               for i,(label,t) in enumerate(zip(labels,times),1)))
        with subprocess.Popen([helper, "--capture", str(path)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={},clientInfo=dict(name="rr-check", version="1")))
            rpc("notifications/initialized", {}, True)
            text, = json.loads(call("compare_display",observations=observations,radius_ms=100))["candidates"]
            assert text["command"] == "24" and text["byte_index"] == 0 and text["frame_byte_index"] == 4
            time, = json.loads(call("compare_clock",observations=clock,radius_ms=100))["candidates"]
            assert time["command"] == "24" and time["byte_index"] == 3 and time["frame_byte_index"] == 7
            assert "AM/PM" in time["format"]
            rejected("compare_clock",observations=clock,radius_ms=100,write=True)
            rejected("compare_display",observations=observations[1:],radius_ms=100)


check_ibus_observations()
with subprocess.Popen([helper], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc("initialize",dict(protocolVersion="2025-11-25",capabilities={},clientInfo=dict(name="rr-check",version="1")))
    rpc("notifications/initialized",{},True)
    check_tdv8_networks()
print("TDV8 synthetic OBD ranges, shared CAN codes and timed I-bus observations passed")
if os.getenv("RR_TDV8_ONLY") == "1":
    sys.exit(0)


def ds2_frame(data):
    check = 0
    for b in bytes.fromhex(data):
        check ^= b
    return data + f'{check:02X}'


def parking_trace():
    # Synthetic peer only. Exercise a complete response without an adapter.
    parts = [dict(event="session",version=1,pin=8,protocol="DS2",module="PAM",
                  vin="SALLMAM738A123456",origin="recording")]
    for t, (q, response) in enumerate([("430400","430AA0112233445566"),
                                        ("43050401","4320A000008000"+"00"*24),
                                        ("43050402","4320A000"+"00"*24+"004000")]):
        parts.extend([dict(t=t,dir="tx",data=ds2_frame(q)),dict(t=t+.1,dir="rx",data=ds2_frame(response))])
    return "\n".join(map(json.dumps, parts))


def check_catalog():
    tools = rpc('tools/list', {})['result']['tools']
    requests = {'request_session', 'request_measurement'}
    read_only = {
        'analyze_capture', 'check_connection', 'collect_usb', 'compare_broadcasts', 'compare_clock', 'compare_configurations', 'compare_display', 'compare_events',
        'compare_heights', 'compare_scans', 'compare_series', 'compare_states', 'coverage',
        'diagnose_session', 'extract_field', 'identify_vehicle', 'inspect_packets',
        'list_configuration', 'list_measurements', 'list_monitor_options',
        'list_pinpoints', 'list_services', 'lookup_code', 'lookup_workshop',
        'measurement_series', 'module_evidence', 'read_events', 'search_workshop',
    }
    assert sorted(t['name'] for t in tools) == sorted(read_only | requests)
    for t in tools:
        assert t['annotations']['readOnlyHint'] is (t['name'] in read_only), t['name']
    watch, = [t["inputSchema"] for t in tools if t["name"] == "collect_usb"]
    assert watch["required"] == ["wait_seconds"]
    assert set(watch["properties"]) == {"wait_seconds", "arm", "watch_id"}
    comparison, = [t['inputSchema'] for t in tools if t['name'] == 'compare_configurations']
    assert set(comparison['required']) == set(comparison['properties']) == {'query', 'offset'}
    services, = [t['inputSchema'] for t in tools if t['name'] == 'list_services']
    assert set(services['required']) == {'year', 'engine', 'query', 'offset'}
    assert set(services['properties']) == set(services['required']) | {'evidence'}
    return tools


def check_workshop(enabled, session=False):
    params = dict(year=2008, engine='3.6 TDV8', module='PCM', code='P132B-22')
    tools = check_catalog()
    tool, = [t for t in tools if t['name']=='lookup_workshop']
    assert tool['annotations']['readOnlyHint'] and set(tool['inputSchema']['required']) == set(params)
    assert json.loads(call('coverage'))['workshop_library'] is enabled
    for bad in (dict(year=2003, engine='3.0 Td6'), dict(year=2011),
                dict(module=''), dict(module='PCM*'), dict(module=['PCM']),
                dict(code='P132'), dict(code='P132B-'), dict(code='P132B-2G'),
                dict(code='P132B-22*'), dict(code='0x'), dict(code='0x123'),
                dict(code='0x12345678'), dict(code='£123'), dict(execute=True)):
        rejected('lookup_workshop', **dict(params, **bad))
    scan = Path('tests/survey.log').read_text()
    report = json.loads(call('diagnose_session') if session else call('analyze_capture', log=scan))
    assert 'H_ACTION_' not in json.dumps(report)
    search = dict(year=2008, engine="3.6 TDV8", query="", offset=0)
    if not enabled:
        rejected('search_workshop', **search)
        rejected('lookup_workshop', **params)
        assert 'workshop_hint' not in json.dumps(report)
        return
    first = json.loads(call("search_workshop", **search))
    assert first['total'] == 1077 and first['next_offset'] == 50 and len(first['entries']) == 50
    assert all(set(row) == {'group','engine_condition','module','code','description'} for row in first['entries'])
    final = json.loads(call("search_workshop", **dict(search, logger_only=True, offset=100)))
    assert final['total'] == 105 and final['next_offset'] is None and len(final['entries']) == 5
    results = json.loads(call("search_workshop", **dict(search, query="pCm TURBO actuator", logger_only=True)))
    assert any(r['code']=='P132B-22' and r['module']=='PCM' for r in results['entries'])
    rejected("search_workshop", **dict(search, query="A"*161))
    rejected("search_workshop", **dict(search, query="A\nB"))
    rejected("search_workshop", **dict(search, year=2003))
    rejected("search_workshop", **dict(search, execute=True))
    record, = report['sdd_candidates']
    hint = record['workshop_hint']
    assert hint['arguments'] == params and hint['tool'] == 'lookup_workshop'
    assert hint['mentions_logger'] and record['source'] == 'hs0 18DAF110'
    result = json.loads(call(hint['tool'], **hint['arguments']))
    assert result['total'] == hint['screen_count'] == len(result['screens'])
    assert 'Reference data only' in result['note'] and not result['breakpoint_note']
    screen, = [s for s in result['screens'] if s['screen_id'] == '34773']
    assert (screen['module'],screen['code'],screen['group'],screen['engine'],screen['link']) == (
        'PCM','P132B-22','MY07','V8DIESEL','fault type')
    lines = screen['lines']
    # Check order and context using references only. Never print the private text.
    assert all(line['text'] for line in lines)
    assert [line['reference'] for line in lines if line['logger']] == ['H_ACTION_286']
    assert [line['reference'] for line in lines if line['reference'].startswith('H_ACTION_')] == [
        'H_ACTION_280', 'H_ACTION_286', 'H_ACTION_287', 'H_ACTION_288',
        'H_ACTION_289', 'H_ACTION_290', 'H_ACTION_5']
    def lookup(**changes):
        return json.loads(call('lookup_workshop', **dict(params, **changes)))
    general = json.loads(call("coverage"))["general_workshop"]
    petrol = lookup(engine="4.2 V8 SC",code="P0154-00")["screens"]
    assert [s["screen_id"] for s in petrol if s["link"]=="general fault type"] == (["23528"] if general else [])
    assert petrol[-1]["screen_id"] == "23363" and petrol[-1]["link"]=="base"
    assert all(s["screen_id"]!="23528" for s in lookup(code="P0154-00")["screens"])
    assert all(s["link"]=="fault type" for s in lookup(code="P0336-31")["screens"])
    gear = lookup(year=2010,module="GSM",code="U0001-88")["screens"]
    assert [s["screen_id"] for s in gear if s["link"]=="general fault type"] == (["52237"] if general else [])
    assert lookup(module='pcm',code='p132b-22') == result
    alternate = {s['screen_id'] for s in lookup(code='P132B-21')['screens']}
    assert '34772' in alternate and '34773' not in alternate
    for other in (dict(code='P132B'), dict(code='P132B-00'), dict(module='TCM'),
                  dict(engine='4.2 V8 SC')):
        assert lookup(**other)['screens'] == []
    assert 'MY07' in lookup(year=2006, engine='4.2 V8 SC')['breakpoint_note']
    direct = call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B-22')
    assert 'H_ACTION_' not in direct and 'screens' not in json.loads(direct)
    for unrelated in (
        scan.replace('18DAF110','18DAF118'),  # wrong module for this code
        scan.replace('18DAF110#0759','18DAF118#0759'),  # no VIN on the fault source
        scan.replace('075902AF132B2209','044301132B000000'),  # OBD base code
        scan + fixture.read_text(),  # conflicting VIN
    ):
        assert 'workshop_hint' not in call('analyze_capture',log=unrelated)
    print('Exact workshop lookup, logger context, suffix and same-source VIN checks passed')


def check_raw_monitors():
    # Real stdio helper, simulated local approval socket. No USB permission.
    import socket
    import time
    global proc
    profile = dict(year=2008, engine="3.6 TDV8")
    log = Path("tests/fixtures/unscaled.log").read_text()

    def initialize():
        rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={},
                              clientInfo=dict(name="rr-check", version="1")))
        rpc("notifications/initialized", {}, True)

    with tempfile.TemporaryDirectory(dir="/tmp") as empty, subprocess.Popen(
            [helper, "--app"], env=dict(os.environ, HOME=empty),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        initialize()
        rejected("list_monitor_options", **profile)
        rejected("request_measurement", **profile, key=0)
        assert "monitor" not in json.loads(call("analyze_capture", log=log))
        print("Raw monitor options and conversions withheld without library access")
    if not index:
        return

    with tempfile.TemporaryDirectory(dir="/tmp") as home, socket.socket(socket.AF_UNIX) as listener:
        directory = Path(home) / ".rr-diagnostics"
        directory.mkdir(mode=0o700)
        listener.bind(str(directory / "v1.sock"))
        listener.settimeout(3)
        listener.listen(1)
        with subprocess.Popen([helper, "--app", "--sdd", index], env=dict(os.environ, HOME=home),
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            initialize()
            options = json.loads(call("list_monitor_options", **profile))
            choices = options["choices"]
            assert options["total"] == len(choices) == 30 and "raw count" in options["note"]
            assert all(r["raw_count"] == r["title"].startswith("raw count") for r in choices)
            raw = {r["identifier"]: r for r in choices if r["raw_count"]}
            assert {(did, r["module"], r["source"]) for did, r in raw.items()} == {
                ("D902", "TCCM", "hs0 18DAF119"), ("D906", "TCCM", "hs0 18DAF119"),
                ("D118", "PBM", "hs0 18DAF12A")}
            assert all(("raw count" in r["review"]) == ("raw count" in r["title"]) for r in choices)
            assert len({r["key"] for r in choices}) == len(choices)
            for did, prefix, values in [
                ("D902", "0462D902", [127, 128, 255]), ("D118", "0562D118", [32767, 32768, 65535])
            ]:
                # Synthetic response layouts only. Reuse the fixture's VIN.
                source = raw[did]["source"]
                rows = [s.replace("hs0 18DAF119", source) for s in log.splitlines()[:4]]
                width = 2 if did == "D902" else 4
                rows += [f"({i+1}) {source}#{prefix}{v:0{width}X}" for i, v in enumerate(values)]
                report = json.loads(call("analyze_capture", log="\n".join(rows)))
                points = report["monitor"]["samples"]
                assert [p["value"] for p in points] == values
                assert all(p["source"] == source and "raw count" in p["signal"]
                           and did in p["signal"] for p in points)
            key = raw["D906"]["key"]
            for bad in (dict(confirmed=True), dict(execute=True), dict(identifier="D906"),
                        dict(additional_keys=[key]), dict(additional_keys=[raw["D118"]["key"]])):
                rejected("request_measurement", **profile, key=key, **bad)
            assert json.loads(call("coverage"))["app_session"]["state"] == "idle"
            # A different valid DID on the same controller must never pass
            # just because the older one-key format omits the plan header.
            wrong = json.loads(call("request_measurement", **profile, key=raw["D902"]["key"]))
            peer, _ = listener.accept()
            with peer:
                peer.settimeout(3)
                assert peer.recv(12, socket.MSG_WAITALL)[:5] == b"M" + bytes.fromhex(wrong["code"])
                payload = log.encode()
                peer.sendall(bytes([2]) + len(payload).to_bytes(4, "big") + payload)
                deadline = time.monotonic() + 3
                while True:
                    state = json.loads(call("coverage"))["app_session"]
                    if state["state"] == "closed":
                        break
                    assert state["state"] == "waiting" and time.monotonic() < deadline, state
                    time.sleep(.01)
                assert "No operator-selected log" in call("diagnose_session")
            request = json.loads(call("request_measurement", **profile, key=key))
            assert request["state"] == "waiting" and request["action"] == "measurement"
            peer, _ = listener.accept()
            with peer:
                peer.settimeout(3)
                expected = b"M" + bytes.fromhex(request["code"]) + (2008).to_bytes(2, "big") + bytes(1)
                assert peer.recv(12, socket.MSG_WAITALL) == expected + key.to_bytes(4, "big")
                assert "No operator-selected log" in call("diagnose_session")
                rejected("request_measurement", **profile, key=raw["D902"]["key"])
                payload = log.encode()
                peer.sendall(bytes([2]) + len(payload).to_bytes(4, "big") + payload)
                deadline = time.monotonic() + 3
                while True:
                    state = json.loads(call("coverage"))["app_session"]
                    if state["state"] == "ready":
                        break
                    assert state["state"] == "waiting" and time.monotonic() < deadline, state
                    time.sleep(.01)
                assert state["code"] == request["code"] and state["synthetic"]
                result = json.loads(call("diagnose_session"))["monitor"]
                assert "raw count" in result["note"]
                points = result["samples"]
                assert [p["value"] for p in points] == [32767, 32768, 65535]
                assert all(p["source"] == raw["D906"]["source"] and "raw count" in p["signal"]
                           and "D906" in p["signal"] for p in points)
                assert json.loads(call("request_session", action="release"))["state"] == "idle"
                assert "No operator-selected log" in call("diagnose_session")
                assert peer.recv(1) == b""
            print("Raw monitor labels, module isolation, synthetic grant, unsigned values and release passed")


if os.getenv("RR_RAW_MONITOR_ONLY") == "1":
    check_raw_monitors()
    sys.exit(0)


if os.getenv('RR_MCP_WORKSHOP_ONLY') == '1':
    # A private index is optional. Include the previous cache to test migration.
    cases = [(None, False)]
    if os.getenv('RR_SDD_LEGACY_INDEX'):
        cases.append((os.environ['RR_SDD_LEGACY_INDEX'], False))
    if index:
        cases.append((index, True))
    for path, enabled in cases:
        launch = [helper, '--capture', 'tests/survey.log'] + (['--sdd', path] if path else [])
        with subprocess.Popen(launch, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
            rpc('notifications/initialized',{},True)
            check_workshop(enabled,session=True)
            print('Workshop policy verified', 'current' if enabled else 'legacy' if path else 'no grant')
    if index:
        with subprocess.Popen([helper, '--sdd', index], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
            rpc('notifications/initialized',{},True)
            assert not json.loads(call('coverage'))['operator_capture']
            check_workshop(True)
    sys.exit(0)


check_raw_monitors()
proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
try:
    intro = rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    assert 'tools' in intro['result']['capabilities']
    rpc('notifications/initialized',{},True)
    tools = check_catalog()
    dims = dict(year=2008, measured_mm=[491,495,480,486], indicated_mm=[-3,-1,-1,2])
    heights = json.loads(call("compare_heights", **dims))
    assert heights["front"]["residual_mm"] == 2 and heights["front"]["below_three_mm"]
    assert heights["rear"]["residual_mm"] == 3 and not heights["rear"]["below_three_mm"]
    for change in (dict(year=2010),dict(measured_mm=[0]*4),dict(indicated_mm=[2]*3),
                   dict(indicated_mm=[0.1]*4),dict(write=True)):
        rejected("compare_heights", **{**dims,**change})
    print("Suspension comparison and refusals passed")
    if os.getenv("RR_HEIGHT_ONLY") == "1":
        sys.exit(0)
    print([x['name'] for x in tools])
    check_workshop(json.loads(call('coverage'))['workshop_library'])
    assert json.loads(call('coverage'))['app_session']['state']=='disabled'
    assert not json.loads(call('coverage'))['configuration_summary']
    assert not json.loads(call('coverage'))['configuration_comparison']
    rejected('compare_configurations', query='', offset=0)
    rejected('list_configuration', query='', offset=0)
    rejected('request_session',action='current')
    rejected('collect_usb',wait_seconds=0)
    assert not json.loads(call('coverage'))['usb_identification']
    access = json.loads(call('coverage'))['request_access']
    assert not access['app_configured'] and not access['usb_review_configured']
    assert json.loads(call('coverage'))['operator_capture']
    assert json.loads(call('coverage'))['sdd169'] == bool(index)
    assert 'sdd_candidates' not in json.loads(call('diagnose_session'))
    assert json.loads(call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B-22'))['sdd_total'] == int(bool(index))
    profile = dict(year=2008, engine='3.6 TDV8', offset=0)
    assert json.loads(call('coverage'))['measurement_library']==bool(index)
    if json.loads(call('coverage'))['service_library']:
        assert json.loads(call('list_services', **profile, query=''))['total']==55
        assert json.loads(call('list_services', **profile, query='66030'))['total']==1
    else:
        rejected('list_services', **profile, query='')
    if json.loads(call('coverage'))['service_rules']:
        page = json.loads(call('list_services', **profile, query='66030', evidence=True))
        assert page['total'] == 1 and page['next_offset'] is None
        assert len(page['entries'][0]['branches']) == 4
    else:
        rejected('list_services', **profile, query='66030', evidence=True)
    guidance = json.loads(call('coverage'))['pinpoint_library']
    if guidance:
        for label in ('AHCM','webasto','FBH','vebasko'):
            local=json.loads(call('lookup_code',year=2008,engine='3.6 TDV8',prefix=label))
            assert local['sdd_total']==45 and all(r['module']=='AHCM' for r in local['sdd_matches'])
            assert json.loads(call('list_pinpoints', **profile,query=label))['total']==27
        if json.loads(call('coverage'))['service_library']:
            assert json.loads(call('list_services', **profile,query='Webasto'))['entries'][0]['procedure_id']=='64310'
    if not guidance:
        rejected('list_pinpoints', **profile, query='')
    else:
        def rules(q, module="PCM"):
            return json.loads(call('list_pinpoints',**profile,query=q,module=module))['entries']
        parking = json.loads(call("lookup_code",year=2008,engine="3.6 TDV8",prefix="pam"))
        assert parking["sdd_total"] == 18
        for row in parking["sdd_matches"]:
            for q in (row["code"].upper(), row["code"].lower()):
                hits = json.loads(call("lookup_code",year=2008,engine="3.6 TDV8",prefix=q))
                assert row in hits["sdd_matches"]
        links = [r for n in (0,50) for r in json.loads(call("list_pinpoints",year=2008,
                 engine="3.6 TDV8",query="pam",module="PAM",offset=n))["entries"]]
        assert len(links) == 64 and all(r['linked'] and r['unresolved'] for r in links)
        assert {r['code'].upper() for r in parking['sdd_matches']} - {r['code'].upper() for r in links} == {"0X0010","0X0012"}
        print("All 18 local parking-aid codes and 64 conditional references passed")
        assert rules("P132B-22", "TCM")==[]
        pair = rules('P132B-22')
        assert len(pair)==2 and all(r['linked'] and r['unresolved'] and r['subtype'] for r in pair)
        assert pair[0]['procedure']==pair[1]['procedure']!=rules('P132B-21')[0]['procedure']
        assert pair[0]['symptom_path']!=pair[1]['symptom_path']
        assert json.loads(call('list_pinpoints',**profile,query=''))['total']==3484
        assert not json.loads(call('list_pinpoints',year=2008,engine='4.2 V8 SC',query='P132B',offset=0))['entries']
        rejected('list_pinpoints',year=2003,engine='3.0 Td6',query='',offset=0)
        print('Pinpoint module, subtype, symptom and engine checks passed')
    monitor_profile=dict(year=2008,engine='3.6 TDV8')
    rejected('list_monitor_options',**monitor_profile,execute=True)
    rejected('request_measurement',**monitor_profile,key=263)
    if not index:
        rejected('list_monitor_options',**monitor_profile)
        rejected('list_measurements',**profile,query='')
    if index:
        options=json.loads(call("list_monitor_options",**monitor_profile))
        assert options["total"]==30 and len({r["module"] for r in options["choices"]})==11
        assert any(r["identifier"]=="0504" and r["source"]=="hs0 18DAF110" for r in options["choices"])
        assert json.loads(call("list_monitor_options",year=2006,engine="4.2 V8 SC"))["choices"]==[]
        assert not any(r["module"]=="TCM" and r["identifier"]=="DD02" for r in
            json.loads(call("list_monitor_options",year=2011,engine="4.4 TDV8"))["choices"])
        rejected("list_monitor_options",year=2008,engine="5.0 V8")
        brakes=json.loads(call('lookup_code',year=2008,engine='3.6 TDV8',prefix='ABS'))
        assert brakes['sdd_total']==144 and all(r['module']=='VDM' for r in brakes['sdd_matches'])
        matches = json.loads(call('list_measurements',**profile,query=''))
        assert matches['total']==6426 and len(matches['entries'])==50
        specific=json.loads(call('list_measurements',**profile,query='',l322_only=True))
        early=json.loads(call('list_measurements',year=2004,engine="3.0 Td6",query="",offset=0,l322_only=True))
        assert early['total']==9 and "2004.5" in early['breakpoint_note']
        transition=json.loads(call('list_measurements',year=2006,engine="4.2 V8 SC",query="",offset=0,l322_only=True))
        assert transition['total']==15+58+37+40 and 'MY07' in transition['breakpoint_note']
        assert specific['total']==52 and all(x['group']=='MY07' for x in specific['entries'])
        for year, engine, subtype in [(2010,'3.6 TDV8','3.6L'),(2011,'4.4 TDV8','4.4L')]:
            subset=[]
            for offset in range(0,150,50):
                subset.extend(json.loads(call('list_measurements',year=year,engine=engine,offset=offset,query='',l322_only=True))['entries'])
            assert len(subset)==55+17+20 and [x['subtype'] for x in subset if x['subtype']]==[subtype]*20
        pcm = json.loads(call('list_measurements',**profile,query='0504'))
        assert any(x['group']=='MY07' and x['engine']=='V8DIESEL' and x['unit']=='kg/h' for x in pcm['entries'])
        rejected('measurement_series',**profile,key=0,source='can0 7E8')
        rejected('list_measurements',**profile,query='',source='can0 7E8')
        hit = json.loads(call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B-22'))['sdd_matches'][0]
        assert hit['module']=='PCM' and len(hit['possible_causes'])==5
        assert json.loads(call('lookup_code',year=2008,engine='4.2 V8 SC',prefix='P132B-22'))['sdd_total']==0
        data = bytes.fromhex('62f190') + b'SALLMAM738A123456'
        frames = [b'\x10\x14'+data[:6], b'\x21'+data[6:13], b'\x22'+data[13:], bytes.fromhex('075902AF132B2209')]
        sample = ''.join(f'({i}) can0 7E8#{f.hex()}\n' for i,f in enumerate(frames))
        result = json.loads(call('analyze_capture',log=sample))
        assert result['sdd_candidates'][0]['candidates']==[hit]
        if guidance:
            assert result['sdd_candidates'][0]['pinpoints']==pair
        assert 'sdd_candidates' not in json.loads(call('analyze_capture',log=sample+fixture.read_text()))
        print('Private SDD lookup, VIN selection and ambiguity checks passed')
    assert json.loads(call('identify_vehicle',vin='SALLMAM738A123456'))['candidate']['year']==2008
    assert 'control performance' in call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B')
    assert json.loads(call('diagnose_session'))['responder_count']==3
    assert json.loads(call('diagnose_session'))['obd_last_reported_counts']=={'can0 7E8':{'stored':1}}
    scan = Path('tests/survey.log').read_text()
    report = json.loads(call('analyze_capture',log=scan))
    replies = {r['source']:r for r in report['uds_sources']}
    assert report['uds_source_count']==4 and len(report['route_candidates'])==20
    evidence=report['network_evidence']
    assert evidence['year']==2008 and 'DS2' in evidence['legacy'] and 'MOST' in evidence['audio']
    hs,ms=(evidence['can_by_log_interface'][k] for k in ['hs0','ms0'])
    assert sorted(hs['fault_reply'])==['hs0 18DAF110','hs0 18DAF12B']
    assert hs['other_uds_reply']==['hs0 18DAF118'] and len(hs['no_matching_uds_evidence'])==10
    assert not ms['fault_reply'] and ms['other_uds_reply']==['ms0 18DAF180'] and len(ms['no_matching_uds_evidence'])==6
    for year,code,check in [(2002,'C','TestBook'),(2004,'C','2004.5'),(2005,'C','Transition'),(2006,'C','MY06'),(2010,'7','earlier'),(2012,'H','earlier')]:
        vin='SALLMAM'+code+'3'+'23456789ABC'[year-2002]+'A123456'
        changed=scan.replace('214C4D414D373338','21'+vin[3:10].encode().hex())
        ev=json.loads(call('analyze_capture',log=changed))['network_evidence']
        assert ev['year']==year and check in ev['legacy'],ev
        if year<2007:
            assert not ev['can_by_log_interface']
        else:
            assert len(ev['can_by_log_interface']['hs0']['no_matching_uds_evidence'])==11
    assert replies['hs0 18DAF110']['module_candidate']=='PCM'
    assert replies['hs0 18DAF12B']['last_record_count']==0
    assert replies['ms0 18DAF180']['last_record_count'] is None
    assert replies['ms0 18DAF180']['last_negative']=='19 · NRC 31'
    assert replies['hs0 18DAF118']['module_candidate'] is None
    mixed = json.loads(call('analyze_capture',log=scan+fixture.read_text()))
    assert not mixed['network_evidence']['can_by_log_interface'] and mixed['network_evidence']['year'] is None
    assert not mixed['route_candidates'] and all(r['module_candidate'] is None for r in mixed['uds_sources'])
    if index:
        both = json.loads(call('analyze_capture',log=scan+'(0.13) hs0 18DAF12B#075902AF132B2209'))
        assert [x['source'] for x in both['sdd_candidates']]==['hs0 18DAF110','hs0 18DAF12B']
        by_address = Path('tests/fixtures/address.log').read_text()
        addressed = json.loads(call('analyze_capture', log=by_address))
        assert [x['source'] for x in addressed['sdd_candidates']] == ['hs0 18DAF110']
    print("UDS uncertainty, route selection and per-source results passed")
    assert 'C1A20' in call('read_events',offset=0)
    assert 'P0401' in call('analyze_capture',log=fixture.read_text())
    legacy=json.loads(call('analyze_capture',log='(0.5) ds2 4304A0E7'))
    assert legacy['network_evidence']['ds2_packets']==1
    assert legacy['candidate_ids']==['DS2 43'] and legacy['fault_count']==0 and not legacy['obd_last_reported_counts']
    paired = "seconds,channel,frame\n0.1,pin8-tx,43040047\n0.2,ibus,800CE724010031373A343920207F\n0.3,pin8-rx,4304A0E7"
    observed = json.loads(call("analyze_capture", log=paired))
    assert observed["network_evidence"]["ibus_packets"] == 1
    assert observed["first_50_pin8_windows"][0].endswith("timing only · status A0")
    assert observed["display_time_candidates"]["last"].endswith("17:49")
    # I-bus time input start
    assert "ibus_clock_inputs" not in observed
    clock_log = Path("tests/fixtures/ibus-clock.csv").read_text()
    clock = json.loads(call("analyze_capture", log=clock_log))
    inputs = clock["ibus_clock_inputs"]
    assert inputs["count"] == 1 and "timing evidence only" in inputs["limits"]
    assert inputs["first_20"] == [dict(packet=2, seconds=0.2, entered="01:26",
        alternative=None, before="17:49", after="01:26", comparison_available=True,
        pin8_request=1, pin8_reply=3)]
    assert clock["candidate_ids"] == ["DS2 43"] and clock["fault_count"] == 0
    damaged = json.loads(call("analyze_capture", log=clock_log.replace("4304A0E7", "4304A0E6")))
    withheld = damaged["ibus_clock_inputs"]["first_20"][0]
    assert not withheld["comparison_available"]
    assert all(withheld[k] is None for k in ("before", "after", "pin8_request", "pin8_reply"))
    twelve = json.loads(call("analyze_capture", log="(?) ibus 3B068040010C00F0"))
    entry = twelve["ibus_clock_inputs"]["first_20"][0]
    assert entry["seconds"] is None and entry["alternative"] == "00:00" and entry["entered"] == "12:00"
    print("I-bus clock observations, damaged pairs and noon ambiguity passed")
    # I-bus time input end
    assert observed["candidate_ids"] == ["DS2 43"] and not observed["obd_last_reported_counts"]
    assert not observed["parking_aid_candidates"] and not observed["profile_candidates"]
    pam = json.loads(call("analyze_capture",log=parking_trace()))
    assert pam["parking_aid_candidates"][2].endswith("slot 18 · 40 · present bit")
    assert not pam["fault_count"] and not pam["profile_candidates"]
    print("Paired observations, untied VIN labels and candidate fault blocks passed")
    if os.getenv('RR_D4_SESSION'):
        # Public Discovery 4 read replies only. CAN segmentation and timing are synthetic.
        external = json.loads(Path(os.environ['RR_D4_SESSION']).read_text())
        assert external['metadata']['vehicle_program']=='L319'
        checked = empty = records = 0
        for e in external['exchanges']:
            if e['kind']!='read_fault_codes' or not e['response']:
                continue
            assert e['request']=='19 02 AF' and e['response'].startswith('59 02 ')
            data = bytes.fromhex(e['response'])
            if len(data)<=7:
                frames = [bytes([len(data)])+data]
            else:
                frames = [(0x1000+len(data)).to_bytes(2,'big')+data[:6]]
                for i in range(6,len(data),7):
                    frames.append(bytes([0x20+len(frames)%16])+data[i:i+7])
            source = {'hs-can':'hs0','ms-can':'ms0'}[e['route']] + ' ' + e['response_id'][2:]
            log = ''.join(f'({i/100:.3f}) {source}#{b.hex()}\n' for i,b in enumerate(frames))
            decoded = json.loads(call('analyze_capture',log=log))
            assert decoded['malformed']==0 and decoded['route_candidates']==[]
            row, = decoded['uds_sources']
            assert row['source']==source and row['module_candidate'] is None
            assert row['status_availability']==data[2] and row['last_record_count']==len(e['fault_codes'])
            assert [(f['code'],f['status']) for f in decoded['faults']]==[
                (c['code']+'-'+c['failure_type'],int(c['status'],16)) for c in e['fault_codes']]
            checked += 1
            empty += int(not e['fault_codes'])
            records += len(e['fault_codes'])
        assert (checked,empty,records)==(30,23,10)
        print('Discovery 4 response payloads passed, including 23 explicit empty results')
    if os.getenv('RR_DS2_FIXTURES'):
        for name, count in [('ident',1),('dtc',2)]:
            data=(Path(os.environ['RR_DS2_FIXTURES']) / f'car-koeo-{name}.jsonl').read_text()
            trace=json.loads(call('analyze_capture',log=data))
            assert trace['packet_count']==count and trace['fault_count']==0 and trace['malformed']==0
            assert trace['candidate_ids']==['DS2 12']
        scan=(Path(os.environ['RR_DS2_FIXTURES'])/'car-koeo-scan.jsonl').read_text()
        trace=json.loads(call('analyze_capture',log=scan))
        assert trace['unsupported']==12 and trace['candidate_ids']==['DS2 00','DS2 12','DS2 44']
        assert trace['malformed']>0 and trace['fault_count']==0
        print('DS2 physical BMW reference frames passed')
    assert 'P0401' in call('compare_scans',before=fixture.read_text(),after='(1) can0 7E8#024300')
    assert json.loads(call('inspect_packets',source='can0 7E8',offset=0))['total']==5
    field=dict(source='can0 7E8',prefix='410C',start_bit=16,bits=16,little_endian=False,signed=False,scale=0.25,bias=0)
    assert json.loads(call('extract_field',field=field,offset=0))['time_and_value'][0][1]==800
    d = json.loads(call('compare_series',reference=[100,160],observed=[100,130]))
    assert d['signed_peak']==-30 and d['mean_absolute_error']==15
    off='(1) can0 234#00\n'*3
    on='(1) can0 234#80\n'*3
    raw = Path('tests/fixtures/configuration-can.log').read_text()
    diff = call('compare_broadcasts', before=raw, after=raw.replace('401#0415','401#04FF'))
    primary, companion = json.loads(diff)['blocks']
    assert primary['changed_offsets']==[21] and primary['compared_bytes']==196
    assert companion['compared_bytes']==245 and companion['excluded_slots']==[2]
    assert 'SALLM' not in diff and '53414C4C' not in diff
    for other in (raw.replace('30303030303014','30303030303114'),raw.replace('ms0','hs0'),
                  'x'*262145, 'tests/fixtures/configuration-can.log', fixture.read_text()):
        rejected('compare_broadcasts', before=raw, after=other)
    rejected('compare_broadcasts', before=raw, after=raw, execute=True)
    assert json.loads(call('compare_states',off_1=off,on_1=on,off_2=off,on_2=on))['candidates'][0]['bit_lsb0']==7
    assert all(t['name']!='simulate_change' for t in tools)
    rejected('compare_series',reference=[100],observed=[])
    rejected('simulate_change',action='write_ccf')
    rejected('send_can',data='00')
    rejected('read_events',offset=0,path='/tmp/other')
    print("MCP protocol, all tools and refusal cases passed")
finally:
    proc.stdin.close()
    try:
        proc.wait(timeout=4)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
        raise

if os.getenv('RR_2010_CSV'):
    with subprocess.Popen([helper, '--raw', os.environ['RR_2010_CSV']] + (['--sdd', index] if index else []), stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
        rpc('notifications/initialized',{},True)
        sample = json.loads(call('diagnose_session'))
        primary, companion = sample['configuration_broadcasts']
        assert primary['year']==2010 and primary['repeated']==28 and primary['complete_cycles']==0
        assert companion['conflicts']==[2] and companion['repeated']==35
        heater, = sample['heater_can_candidates']
        assert (heater['paired'],heater['requests'],heater['replies'])==(313,379,382)
        assert (heater['conflicts'],heater['sdd_high'],heater['monitor_high'])==(28,93,65)
        clock, = sample['calendar_candidates']
        assert clock['source']=='csv0 000004D2' and clock['frames']==478 and clock['minute_rollovers']==2
        assert clock['first']=='2026-12-25 19:46:02' and clock['last']=='2026-12-25 19:52:47'
        assert sample['sequence_gaps']==45 and sample['source_count']==68
        assert sample['packet_count']==51695 and sample['fault_count']==sample['responder_count']==0
        assert json.loads(call('inspect_packets',source="csv0 0000073B",offset=380))['total']==382
        assert "sequence discontinuity" in call('read_events',offset=0)
        if index:
            source=dict(year=2010,engine='3.6 TDV8',source='csv0 0000073B',offset=0)
            fields=json.loads(call('list_measurements',**source,query=''))
            assert fields['total']==12 and fields['capture_incomplete']
            assert all(x['group']=='' and x['identifier']=='9A06' for x in fields['entries'])
            disputed=next(x for x in fields['entries'] if x['warning'].startswith('Disputed'))
            result=json.loads(call('measurement_series',**source,key=disputed['key']))
            assert result['total']==128 and result['capture_incomplete']
            assert all(p['state']==p['value']==None for p in result['points'])
            assert sum(p['raw'] for p in result['points'])==93
            other=next(x for x in fields['entries'] if x['start']==0 and x['shift']==4)
            second=json.loads(call('measurement_series',**source,key=other['key']))
            assert len(second['points'])==128 and all(x['state'] for x in second['points'])
            assert sum(a['raw']!=b['raw'] for a,b in zip(result['points'],second['points']))==28
            print('SDD measurements matched 128 frames and preserved 28 disagreements')
        print("2010 L322 raw capture passed")

with subprocess.Popen([helper, '--raw', 'tests/timeline.csv'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    result = json.loads(call('diagnose_session'))
    assert result['clip_status'] == 'stopped' and result['packet_count'] == 8
    assert not result['candidate_ids'] and not result['obd_last_reported_counts']
    m = result['event_markers'][0]
    assert m['compared'] == 2 and m['changed'] == 1 and '0080000000000000' in m['differences'][0]
    assert 'Marker 1' in call('read_events', offset=0)
    print("Both CAN widths, raw clip markers and stable bit comparison passed")

with subprocess.Popen([helper, '--raw', 'tests/observations.log'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    obs=[dict(seconds=t, hhmm=value) for t,value in [(1,'13:58'),(61,'13:59'),(121,'14:00')]]
    result=json.loads(call("compare_clock", observations=obs, radius_ms=120))
    assert result["total"] == 3 and result["distinct_hours"] == 2
    rejected("compare_clock",observations=obs[:2],radius_ms=100)
    rejected("compare_clock",observations=obs,radius_ms=10000)
    rejected("compare_clock",observations=obs,radius_ms=100,execute=True)
    print("Clock correlation and malformed observation rejection passed")

# Calendar step start
with subprocess.Popen([helper, '--raw', 'tests/fixtures/clockstep.csv'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    result = json.loads(call('diagnose_session'))
    step, = result["calendar_steps"]
    assert step["shift_seconds"] == 60 and step["gap_seconds"] == 1
    assert step["marker_delta"] == 0.5 and step["marker"] == 1
    assert not result["calendar_candidates"] and not result["fault_count"]
    assert "Calendar jump candidate" in call("read_events",offset=0)
    print("Clock jump evidence remained separate from ordinary calendar progression")

# Display matching start
with tempfile.TemporaryDirectory() as folder:
    raw = Path(folder) / "display.log"
    labels = ["", "ONE", "TWO", "SIX", "ONE"]
    obs = [dict(seconds=i, label=label) for i, label in enumerate(labels, 1)]
    raw.write_text("".join(f"({i}) hs0 123#AA{(label or '   ').encode().hex()}\n"
                           for i, label in enumerate(labels, 1)))
    for mode in ("--raw", "--capture"):
        with subprocess.Popen([helper, mode, str(raw)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={}, clientInfo=dict(name="rr-check", version="1")))
            rpc("notifications/initialized", {}, True)
            if mode != "--raw":
                rejected("compare_display", observations=obs, radius_ms=120)
                continue
            tools = check_catalog()
            assert next(t for t in tools if t["name"] == "compare_display")["annotations"]["readOnlyHint"]
            result = json.loads(call("compare_display", observations=obs, radius_ms=120))
            assert result["total"] == 1 and result["candidates"][0]["byte_index"] == 1
            rejected("compare_display", observations=obs[1:], radius_ms=120)
            rejected("compare_display", observations=obs, radius_ms=120, execute=True)
            rejected("compare_display", observations=[dict(obs[0], command="X")] + obs[1:], radius_ms=120)
    print("Display observations matched synthetic bytes only in raw mode")
    event_obs = [dict(seconds=i, value=l) for i,l in enumerate(labels, 1)]
    readings = ["", "19:32", "21:44", "23:55", "19:32"]
    clock_obs = [dict(seconds=i, value=l) for i,l in enumerate(readings, 1)]
    rows = []
    for n in range(301):
        rows.append(f"({n/50}) hs0 111#00")
        if n in (100, 150, 200, 250):
            i = n // 50 - 1
            rows.append(f"({n/50}) hs0 123#AA{labels[i].encode().hex()}")
            rows.append(f"({n/50}) hs0 456#AA{bytes(map(int, readings[i].split(':'))).hex()}")
    raw.write_text("\n".join(rows)+"\n")
    for mode in ("--raw", "--capture"):
        with subprocess.Popen([helper, mode, str(raw)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={}, clientInfo=dict(name="rr-check", version="1")))
            rpc("notifications/initialized", {}, True)
            params = dict(kind="display",observations=event_obs,radius_ms=100)
            if mode != "--raw":
                rejected("compare_events", **params)
                continue
            assert json.loads(call("compare_display",observations=obs,radius_ms=100))["total"] == 0
            hit, = json.loads(call("compare_events", **params))["candidates"]
            assert hit["source"] == "hs0 123" and hit["witness"] == "hs0 111" and hit["byte_index"] == 1
            assert hit["windows"][0] == dict(messages=0, matches=0, first_seconds=None)
            assert hit["windows"][1] == dict(messages=1, matches=1, first_seconds=2.0)
            assert set(hit) == {"source","witness","format","transport","byte_index","windows"}
            clock, = json.loads(call("compare_events", kind="clock",observations=clock_obs,radius_ms=100))["candidates"]
            assert clock["source"] == "hs0 456" and clock["format"] == "binary HM"
            for bad in (dict(kind="other"),dict(kind="clock"),dict(radius_ms=49),dict(radius_ms=500),
                        dict(observations=event_obs[1:]),dict(execute=True),dict(path=str(raw)),
                        dict(observations=[dict(event_obs[0],command="X")]+event_obs[1:])):
                rejected("compare_events", **dict(params, **bad))
    print("Transient clock and display events required an approved raw source and controls")
# Display matching end

with subprocess.Popen([helper, '--capture', 'tests/fixtures/ahcm.jsonl'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    result=json.loads(call('diagnose_session'))
    assert 'synthetic' in result['heater_ds2_label']
    assert [r['code'] for r in result['heater_fault_candidates']]==['0x0608','0x0B04']
    assert result['fault_count']==0 and not result['heater_can_candidates']
    assert result['body_memory'] is None
    print("Synthetic DS2 heater evidence isolated from confirmed fault records")

body_file = Path('tests/fixtures/body.jsonl')
with subprocess.Popen([helper, '--capture', str(body_file)] + (['--sdd', index] if index else []),
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={}, clientInfo=dict(name='rr-check', version='1')))
    rpc('notifications/initialized', {}, True)
    body_log = body_file.read_text()

    def body_result(log):
        report = json.loads(call('analyze_capture', log=log) if log else call('diagnose_session'))
        assert report['fault_count'] == 0 and not report['faults'] and not report['uds_sources']
        assert not report['obd_last_reported_counts'] and not report['heater_fault_candidates']
        assert not report['parking_aid_candidates'] and not report['profile_candidates']
        assert not report.get('sdd_candidates') and report['network_evidence']['year'] is None
        assert 'fault_count' in report['body_memory_limits']
        return report

    session = body_result(None)
    assert session['network_evidence']['ds2_packets'] == 3
    assert any('Synthetic DS2' in check for check in session['next_checks'])
    memory = session['body_memory']
    assert memory == body_result(body_log)['body_memory']
    assert (memory['source'], memory['module'], memory['origin']) == ('DS2 ED', 'BPM', 'synthetic')
    assert (memory['year'], memory['engine']) == (2008, '3.6 TDV8')
    assert memory['faults'] == [
        dict(code='0x0117', raw='1763', present_bit=True, occurrences=3, block=1),
        dict(code='0x0030', raw='3001', present_bit=False, occurrences=1, block=1),
    ]
    rows = list(map(json.loads, body_log.splitlines()))

    def body_trace(*items):
        return '\n'.join(map(json.dumps, items))

    # A missing block or an interrupted read cannot count as a clean empty memory.
    for broken in (body_trace(*rows[:-2]), body_trace(dict(rows[0], origin='incomplete'), *rows[1:]),
                   body_trace(dict(rows[0], pin=7), *rows[1:]), body_trace(dict(rows[0], module='FLM'), *rows[1:])):
        assert body_result(broken)['body_memory'] is None
    empty = body_trace(*rows[:-3], dict(rows[-3], data=ds2_frame('ED05A000')))
    assert body_result(empty)['body_memory']['faults'] == []
    rain = body_trace(dict(rows[0], module='RAIN'), *rows[1:-4],
                      dict(rows[-4], data=ds2_frame('ED0404')), dict(rows[-3], data=ds2_frame('ED05A003')))
    assert body_result(rain)['body_memory']['faults'] == [
        dict(code='0x0003', raw='03', present_bit=None, occurrences=None, block=0)]
    climate = body_trace(dict(rows[0], module='HVAC'), *rows[1:-3],
                         dict(rows[-3], data=ds2_frame('ED05A001')), rows[-2],
                         dict(rows[-1], data=ds2_frame('ED08A001124402')))
    report = body_result(climate)
    sample, = report['body_memory']['faults']
    assert sample['code'] == '0x1204' and sample['raw'] == '124402'
    assert any('130 of 390' in warning for warning in report['next_checks'])
    rejected('analyze_capture', log=body_log, execute=True)
    if index:
        def exact_modules(code):
            found = json.loads(call('lookup_code', year=2008, engine='3.6 TDV8', prefix=code))
            assert found['sdd_total'] == len(found['sdd_matches'])
            return {r['module'] for r in found['sdd_matches'] if r['code'].upper() == code.upper()}

        assert not exact_modules('0x0117') and exact_modules('0x0030') == {'BPM'}
        assert exact_modules('0x0099') == {'LCM'} and exact_modules('0x1204') == {'HVAC'}
        assert {'BPM', 'SCLM', 'RAIN'} <= exact_modules('0x0001')
        assert 'SCLM' in exact_modules('0x0000')
    print('DS2 body memory, untrusted labels, unknown status and empty reply checks passed')

with subprocess.Popen([helper, '--capture', 'tests/fixtures/measurement.log'] + (['--sdd', index] if index else []), stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    result=json.loads(call('diagnose_session'))
    assert result['packet_count']==8 and result['fault_count']==0
    if index:
        points=result['monitor']['samples']
        assert len(points)==7 and [points[0]['value'],points[-1]['value']]==[36,72]
        assert all(p['source']=='hs0 18DAF110' and '0504' in p['signal'] for p in points)
        assert all('state' not in p for p in points)
    else:
        assert 'monitor' not in result
    print('Synthetic manufacturer log checked with library sharing',bool(index))


switches = Path("tests/fixtures/switches.log")
with subprocess.Popen([helper, "--capture", str(switches)] + (["--sdd", index] if index else []),
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc("initialize", dict(protocolVersion="2025-11-25", capabilities={}, clientInfo=dict(name="rr-check", version="1")))
    rpc("notifications/initialized", {}, True)
    log = switches.read_text()
    saved = json.loads(call("diagnose_session"))
    inline = json.loads(call("analyze_capture", log=log))
    if index:
        points = saved["monitor"]["samples"]
        assert points == inline["monitor"]["samples"] and len(points) == 49
        assert sum("state" in p for p in points) == 42
        assert [p["value"] for p in points[::7]] == [0, 1, 1, 0, 0, 1, 1]
        assert [p["value"] for p in points[6::7]] == [0, 0, 0, 1, 1, 1, 0]
        assert [p["value"] for p in points[1::7]] == [0, 0, 1, 0, 0, 0, 0]
        for i, point in enumerate(points):
            assert "128D" in point["signal"] and point["source"] == "hs0 18DAF110"
            if i % 7 == 1:
                assert "state" not in point
            else:
                assert point["state"] == ("Active" if point["value"] else "Inactive")
        mixed = log.replace("18DAF110#0562", "18DAF111#0562", 1)
        assert not json.loads(call("analyze_capture", log=mixed))["monitor"]["samples"]
    else:
        assert "monitor" not in saved and "monitor" not in inline
    print("Manufacturer switch states checked with library sharing", bool(index))


# An explicit process-level grant is independent of capture and library permissions.
ccf = Path('tests/fixtures/ccf.xml')
with tempfile.TemporaryDirectory() as folder:
    shared = Path(folder) / 'summary.xml'
    shared.write_bytes(ccf.read_bytes())
    digest = hashlib.sha256(shared.read_bytes()).hexdigest()
    args = [helper, '--ccf', str(shared), digest]
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
        rpc('notifications/initialized',{},True)
        scope = json.loads(call('coverage'))
        assert scope['configuration_summary'] and not scope['operator_capture'] and not scope['sdd169']
        assert not scope['configuration_comparison']
        rejected('compare_configurations', query='', offset=0)
        shared.unlink()  # Subsequent requests must only access the startup snapshot.
        def settings(query='', offset=0, **filters):
            return json.loads(call('list_configuration', query=query, offset=offset, **filters))
        full = settings()
        assert full['active']=='IPC_SYSTEM' and full['year']==2008
        assert 'SALLMAM738A123456' not in json.dumps(full) and str(shared) not in json.dumps(full) and digest not in json.dumps(full)
        assert full['settings_count']==full['total']==len(full['entries'])==3
        assert full['warnings'] and full['settings_with_differences']==1
        assert {s['role'] for s in full['sources']}=={'master','backup','as_built'}
        assert [s['source_type'] for s in full['sources']] == ['module', 'module', 'file']
        assert full['settings_with_unavailable']==3 and settings(filter='unavailable')['total']==3
        assert settings('ipc_system')['total']==settings('as_built')['total']==3
        row, = settings(filter='differences')['entries']
        assert row['key']=='TEST_AUDIO' and row['value']=='Studio'
        assert row['differences']==[dict(source='PCM_SYSTEM', value='Concert')]
        assert row['unavailable']==['AS_BUILT']
        assert settings('audio', filter='unavailable')['entries']==[row]
        for term in ('test_audiO', 'Listening', 'STUDIO', ' concert ', 'pcm_system', 'AS_BUILT'):
            assert row in settings(term)['entries']
        assert settings('test_count', filter='differences')['total']==0
        assert settings(offset=1, filter='all')['entries']==full['entries'][1:]
        assert settings(offset=3)['entries']==[] and full['next_offset'] is None
        rejected('list_configuration', query='', offset=0, path=str(ccf))
        rejected('list_configuration', query='', offset=0, execute=True)
        rejected('list_configuration', query='', offset=0, filter='write')
        rejected('list_configuration', query='a'*257, offset=0)
        rejected('list_configuration', query='', offset=-1)

    shared.write_bytes(ccf.read_bytes().replace(b'Studio', b'Office'))
    assert len(shared.read_bytes()) == len(ccf.read_bytes())
    for bad in ([str(shared), digest], [str(ccf)], [str(fixture), digest], [str(ccf), digest, '--ccf', str(ccf), digest], []):
        result = subprocess.run([helper, '--ccf', *bad], capture_output=True, input=b'', timeout=5)
        assert result.returncode != 0 and not result.stdout
    print('Configuration summary opt-in, source mismatches, search and snapshot isolation passed')

    # Page past the row limit with distinct synthetic fields in a large summary.
    xml = ccf.read_text()
    region = xml[xml.index('<parameter name="TEST_REGION"'):xml.index('</ccf_data>')]
    shared.write_text(xml.replace(region, ''.join(region.replace('TEST_REGION', 'FIELD_'+str(i)) for i in range(29))))
    args = [helper, '--capture', str(fixture), '--ccf', str(shared), hashlib.sha256(shared.read_bytes()).hexdigest()] + (['--sdd', index] if index else [])
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
        rpc('notifications/initialized',{},True)
        scope = json.loads(call('coverage'))
        assert scope['configuration_summary'] and scope['operator_capture'] and scope['sdd169']==bool(index)
        assert 'TEST_AUDIO' not in call('diagnose_session')
        page = settings('field_')
        assert page['total']==29 and page['next_offset']==len(page['entries'])==25
        tail = settings('field_', offset=page['next_offset'])
        assert tail['next_offset'] is None and len(tail['entries'])==4
        assert len({r['key'] for r in page['entries']+tail['entries']})==29
        print('Configuration summary paging and independent capture access passed')

# CCF pair start
    def changes(query='', offset=0):
        return json.loads(call('compare_configurations', query=query, offset=offset))

    def grant(flag, path):
        return [flag, str(path), hashlib.sha256(path.read_bytes()).hexdigest()]

    # Reuse the 29 distinct fields generated above. Long values force a
    # page break before 25 rows. Every key must still be returned once.
    after = Path(folder) / 'after.xml'
    long_rows = shared.read_text()
    shared.write_text(long_rows.replace('Test region', 'A' * 450))
    after.write_text(long_rows.replace('Test region', 'B' * 450))
    args = [helper, '--capture', str(fixture), *grant('--ccf', shared), *grant('--ccf-after', after)]
    if index:
        args += ['--sdd', index]
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={}, clientInfo=dict(name='rr-check', version='1')))
        rpc('notifications/initialized', {}, True)
        scope = json.loads(call('coverage'))
        assert scope['configuration_comparison'] and scope['operator_capture'] and scope['sdd169'] == bool(index)
        assert 'FIELD_' not in call('diagnose_session')
        page = changes('field_')
        assert page['total'] == 29 and 0 < page['next_offset'] < 25
        rows = list(page['entries'])
        while page['next_offset'] is not None:
            assert page['next_offset'] == len(rows) <= 29
            page = changes('field_', offset=len(rows))
            assert page['entries']
            rows.extend(page['entries'])
        assert len(rows) == 29 and {row['key'] for row in rows} == {'FIELD_' + str(i) for i in range(29)}

    shared.write_bytes(ccf.read_bytes())
    original_after = Path('tests/fixtures/ccf-after.xml').read_bytes()
    after.write_bytes(original_after)
    first, second = grant('--ccf', shared), grant('--ccf-after', after)
    for bad in (second, second + first, first + second[:-1], first + second + second,
                first[:-1] + [second[-1]] + second, first + second[:-1] + [first[-1]],
                first + second[:-1] + ['']):
        result = subprocess.run([helper, *bad], capture_output=True, input=b'', timeout=5)
        assert result.returncode != 0 and not result.stdout
    # A cached file can carry the same display name, role and status as an ECU.
    for source_type in (b'type="file"', b'type="other"', b''):
        after.write_bytes(original_after.replace(b'type="module"', source_type, 1))
        result = subprocess.run([helper, *first, *grant('--ccf-after', after)], capture_output=True, input=b'', timeout=5)
        assert result.returncode != 0 and not result.stdout and b'same known type' in result.stderr

    def tagged(data, label):
        return data.replace(b'<ccf_summary>', b'<ccf_summary><system><session>private-' + label + b'</session></system>')

    for kind, token, match in [(b'module',b'A','same'), (b'module',b'B','different'), (b'file',b'B','different')]:
        shared.write_bytes(tagged(ccf.read_bytes().replace(b'module',kind,1),b'A'))
        after.write_bytes(tagged(original_after.replace(b'module',kind,1),token))
        with subprocess.Popen([helper, *grant('--ccf', shared), *grant('--ccf-after', after)],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={}, clientInfo=dict(name='rr-check', version='1')))
            rpc('notifications/initialized', {}, True)
            page = changes()
            assert page['source_type'] == kind.decode() and page['session_relation'] == match
            assert 'private-' not in json.dumps([page,settings()])
            assert ('saved readings' in page['readback_note']) == (match == 'same')
            assert ('files' in page['readback_note']) == (kind == b'file')
    shared.write_bytes(ccf.read_bytes())
    # Same masked VIN but different serial, even with both updated digests.
    after.write_bytes(original_after.replace(b'SALLMAM738A123456', b'SALLMAM738A123457'))
    result = subprocess.run([helper, *first, *grant('--ccf-after', after)], capture_output=True, input=b'', timeout=5)
    assert result.returncode != 0 and not result.stdout and b'SALLMAM738A123457' not in result.stderr
    after.write_bytes(original_after)
    with subprocess.Popen([helper, *first, *second], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={}, clientInfo=dict(name='rr-check', version='1')))
        rpc('notifications/initialized', {}, True)
        check_catalog()
        scope = json.loads(call('coverage'))
        assert scope['configuration_summary'] and scope['configuration_comparison'] and not scope['operator_capture']
        shared.unlink()
        after.unlink()
        page = changes()
        assert page['year'] == 2008 and page['active'] == 'IPC_SYSTEM'
        assert page['source_type'] == 'module' and page['session_relation'] == 'unknown'
        assert 'fresh vehicle read' in page['readback_note']
        assert page['total'] == page['changes_count'] == 2 and page['unchanged'] == 1
        assert page['next_offset'] is None
        for secret in ('SALLMAM738A123456', *first[1:], *second[1:]):
            assert secret not in json.dumps(page)
        audio, = changes('  TEST_audio ')['entries']
        assert audio['before'] == 'Studio' and audio['after'] == 'Concert'
        assert audio in changes('concert')['entries'] and audio in changes('studio')['entries']
        assert settings('test_audio')['entries'][0]['value'] == 'Studio'
        count_row, = changes('test_count')['entries']
        assert count_row['status'] == 'changed' and '04' in count_row['before'] and '06' in count_row['after']
        assert changes('test_region')['total'] == 0
        assert changes(offset=1)['entries'] == page['entries'][1:]
        assert changes(offset=2)['entries'] == []
        for field in ('path', 'after', 'digest', 'execute'):
            rejected('compare_configurations', query='', offset=0, **{field: str(after)})
        rejected('compare_configurations', query='é' * 129, offset=0)
        rejected('compare_configurations', query='', offset=-1)
    print('Configuration pair grants, vehicle match, immutable snapshots, search and paging passed')
# CCF pair end

# Stored UDS fault values are neither live samples nor additional faults.
with tempfile.TemporaryDirectory() as folder:
    file = Path(folder) / 'stored.log'
    original = Path('tests/fixtures/snapshot.log').read_text()
    def stored_summary(text, share=True):
        global proc
        file.write_text(text)
        command = [helper, '--capture', str(file)] + (['--sdd', index] if share and index else [])
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
            rpc('notifications/initialized',{},True)
            result=json.loads(call('diagnose_session'))
            assert result['freeze_frame_count']==1 and result['channels_count_min_max']=={}
            assert result['fault_count']==1
            selected=json.loads(call("module_evidence", offset=0, source="hs0 18DAF110", snapshot=0))["selected"]
            assert selected["sdd_candidates"]==result["freeze_frames"][0].get("sdd_candidates",[])
            assert selected["data_hex"]==result["freeze_frames"][0]["data_hex"]
            return result['freeze_frames'][0]
    frame = stored_summary(original,False)
    assert frame['code']=='P132B-22' and frame['record']==1 and frame['identifier_count']==2
    assert frame['data_hex']=='05040064050500C8' and not frame['data_truncated']
    assert 'sdd_candidates' not in frame and frame['status']==9
    if index:
        values = stored_summary(original)['sdd_candidates']
        assert [x['value'] for x in values]==[36,72]
        for invalid in [original+'bad line\n', original.replace('18DAF110#10','18DAF118#10',1).replace('18DAF110#214C','18DAF118#214C').replace('18DAF110#2241','18DAF118#2241'), original.replace('220500C8','220400C8')]:
            assert 'sdd_candidates' not in stored_summary(invalid)
    print('UDS stored snapshot, raw bytes and data sharing checked. Library supplied',bool(index))

# Module identification start
with subprocess.Popen([helper, '--capture', 'tests/fixtures/parts.log'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    base = Path("tests/fixtures/parts.log").read_text()
    result = json.loads(call("diagnose_session"))
    assert [r["identifier"] for r in result["module_parts"]] == ["F111","F113","F188","F124"]
    assert result["module_parts"][2]["value"] == "TEST-300-AC"
    assert result["conflicting_part_replies"] == 0 and result["module_part_count"] == 4
    more = "".join(f"({i}) hs0 321#0662{did}413132\n" for i,did in enumerate(["F122","F125","F126"]))
    extra = json.loads(call("analyze_capture",log=more))["module_parts"]
    assert [r["role"] for r in extra] == ["Software strategy","Calibration","Calibration"]
    assert all(r["value"]=="A12" and not r["conflict"] for r in extra)
    def changes(log):
        return json.loads(call("compare_scans",before=base,after=log))["module_parts"]
    assert changes(base)["counts"] == {"same_bytes":4}
    assert changes(base.replace("#2243","#2258"))["counts"] == {"different_bytes":1,"same_bytes":3}
    assert changes("\n".join(base.splitlines()[:-3]))["counts"]["missing_reply"] == 1
    conflicting = base + "(0.15) hs0 18DAF110#0662F111414231\n"
    check = changes(conflicting)
    assert check["counts"]["conflict"] == 1 and check["rows"][0]["after_hex"] is None
    assert not changes(base.replace("21542D31","22542D31"))["available"]
    assert not changes("\n".join(base.splitlines()[3:]))["available"]
    rejected("compare_scans",before=base,after=base.replace("2241313233343536","2241313233343537"))
    rejected("diagnose_session",write=True)
    rejected("coverage",usb=True)
    for key in ["coverage", "diagnose_session"]:
        assert not rpc("tools/call",dict(name=key))["result"].get("isError")
        assert json.loads(call(key))
    print("MCP module parts, identity gates, conflicting and missing replies passed")
# Module identification end

# Extended records start
with subprocess.Popen([helper, '--capture', 'tests/fixtures/extended.log'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={}, clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized', {}, True)
    base = Path("tests/fixtures/extended.log").read_text()
    report = json.loads(call("diagnose_session"))
    assert report["fault_count"] == 1 and report["extended_record_count"] == 1 and report["freeze_frame_count"] == 0
    record, = report["extended_records"]
    assert record["matched"] and not record["issue"] and record["code"] == "P132B-22"
    assert record["occurrences"] == 2 and record["test_now"] == -128 and record["cycles_since_first"] == 200
    assert record["status"] == 9 and record["raw"] == "010C020B03C804021080"
    page = json.loads(call("module_evidence", source="hs0 18DAF110", offset=0))
    assert page["extended_records"] == [record] and page["extended_record_count"] == 1
    assert page["response"]["fault_reply_count"] == 2 and page["next_offset"] is None
    assert "unverified" in report["extended_limits"] and "unverified" in page["extended_limits"]
    rejected("module_evidence", source="hs0 18DAF118", offset=0)
    for malformed, matched in [
        (base.replace("021080", "020180"), True),
        (base.replace("5906132B2209", "5906132B2208"), False),
        (base.replace('"cleanup_uncertain":false', '"cleanup_uncertain":true'), False),
        ("\n".join(base.splitlines()[:-1]), False),
    ]:
        other, = json.loads(call("analyze_capture", log=malformed))["extended_records"]
        assert other["matched"] is matched and other["issue"] and other["raw"]
        assert other["occurrences"] is None and other["test_now"] is None
    print("MCP extended records, provisional counters, status rechecks and unmatched replies passed")
# Extended records end

# Archive start
with subprocess.Popen([helper, '--capture', 'tests/fixtures/archive.log'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
    rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    rpc('notifications/initialized',{},True)
    base = Path("tests/fixtures/archive.log").read_text()
    report = json.loads(call("diagnose_session"))
    coverage, = report["snapshot_coverage"]
    assert coverage["verified"] and coverage["received"] == coverage["listed"] == 2
    assert report["fault_count"] == 1 and report["freeze_frame_count"] == 2
    def changes(log):
        return json.loads(call("compare_scans",before=base,after=log))["snapshot_comparison"]
    assert all(r["state"] == "unchanged" for r in changes(base)["rows"])
    payload = base.replace("#21020105040078","#21020105040079")
    assert changes(payload)["rows"][1]["state"] == "payload_changed"
    for text, expected in [(base,"status_changed"),(payload,"payload_and_status_changed")]:
        row = changes(text.replace("5904132B2308","5904132B2309"))["rows"][1]
        assert row["state"] == expected and row["before_status"] == 8 and row["after_status"] == 9
    for other in [base.replace("5902AF","59027F"),base.replace("18DAF110","18DAF118"),base.replace("#210201","#210301"),"\n".join(base.splitlines()[:-1])]:
        assert not changes(other)["available"]
    print("MCP stored records, payload and status changes, incomplete scans and mismatched sources passed")
# Archive end

# Board start
# The packaged helper runs over stdio against a simulated Unix relay.
# Positive board approvals additionally use the isolated USB test peer.
import socket
import time

with tempfile.TemporaryDirectory(dir='/tmp') as home, socket.socket(socket.AF_UNIX) as listener:
    directory = Path(home) / '.rr-diagnostics'
    directory.mkdir(mode=0o700)
    listener.bind(str(directory / 'v1.sock'))
    listener.settimeout(3)
    listener.listen(1)

    def launch_board_helper(*options, executable=helper):
        return subprocess.Popen([executable, '--app', *options], env=dict(os.environ, HOME=home),
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def initialize_board():
        rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={},
                               clientInfo=dict(name='rr-check', version='1')))
        rpc('notifications/initialized', {}, True)

    def wait_board(state, capture=False, raw=False, timeout=None):
        deadline = time.monotonic() + (timeout or (10 if raw else 3))
        while True:
            result = json.loads(call("coverage"))
            status = result["app_session"]
            if status["state"] == state:
                assert result["operator_capture"] == capture and result["raw_can"] == raw
                if state != "ready" or capture:
                    assert "board" not in status
                return status
            assert time.monotonic() < deadline, status
            time.sleep(.01)

    def ask_board(action="board"):
        if action in ("board", "adapter_check", "listen_29"):
            inventory = json.loads(call("collect_usb", wait_seconds=90))
            assert inventory["synthetic"] and inventory["metadata"]["status"] == "reference_layout_only"
        request = json.loads(call("request_session", action=action))
        assert request["state"] == "waiting" and "board" not in request
        peer, _ = listener.accept()
        peer.settimeout(3)
        expected = {"board": b"U", "adapter_check": b"u", "listen_29": b"l", "current": b"C", "survey": b"S", "identify": b"V", "vin29": b"O",
                    "inspection": b"I", "address": b"D", "media": b"A", "freeze": b"F", "freeze29": b"Z", "telemetry": b"P", "telemetry29": b"X",
                    "calibration": b"K", "obd29": b"E", "readiness29": b"q", "fault29": b"J", "cal29": b"L", "timeline": b"T", "heater": b"H", "parking": b"R",
                    "body": b"Y"}[action]
        assert peer.recv(5, socket.MSG_WAITALL) == expected + bytes.fromhex(request["code"])
        if action in ("board", "adapter_check", "listen_29"):
            assert peer.recv(18, socket.MSG_WAITALL) == bytes([1,0]) + bytes([3])*16
            assert set(request) == {"code", "action", "state"}
        assert wait_board("waiting") == request
        return peer

    def reply_board(peer, payload, flags=4):
        peer.sendall(bytes([flags]) + len(payload).to_bytes(4, 'big') + payload)

    def release_board():
        assert json.loads(call("request_session", action="release")) == {"state":"idle"}
        wait_board("idle")

    with launch_board_helper() as proc:
        initialize_board()
        rejected("request_session", action="board")
        rejected("request_session", action="listen_29")
        wait_board("idle")

        rejected("collect_usb", wait_seconds=90, arm=True)

    # Connection check start
    from concurrent.futures import ThreadPoolExecutor
    with subprocess.Popen([helper], env=dict(os.environ, HOME=home),
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        check_catalog()
        disabled = json.loads(call("check_connection"))
        assert disabled["status"] == "disabled" and disabled["app_version"] is None
        version = disabled["helper_version"]
        assert not disabled["usb_identification"] and not disabled["vehicle_verified"]
        assert set(disabled) == {"status", "app_version", "helper_version", "usb_identification", "vehicle_verified", "next"}
    for allow in (False, True):
        options = ["--usb"] if allow else []
        with launch_board_helper(*options) as proc, ThreadPoolExecutor(1) as pool:
            initialize_board()
            rejected("check_connection", action="board")
            for reply, state, expected in [
                (b"!RR01" + version.encode(), "ready", version),
                (b"!RR0199.0.1", "version_mismatch", "99.0.1"),
                (b"!RR01", "unconfirmed", None),
                (b"!RR020.3.0", "unconfirmed", None),
                (b"!RR010.3.001", "unconfirmed", None),
                (b"!RR010.3.1\0unexpected", "unconfirmed", None),
                (b"!RR01" + b"7"*35, "unconfirmed", None),
                (b"", "unconfirmed", None),
            ]:
                response = pool.submit(call, "check_connection")
                with listener.accept()[0] as check:
                    check.settimeout(3)
                    assert check.recv(5, socket.MSG_WAITALL) == b"?RR01"
                    if reply:
                        check.sendall(reply[:3])
                        check.sendall(reply[3:])
                result = json.loads(response.result(timeout=5))
                assert result["status"] == state and result["app_version"] == expected, result
                assert result["usb_identification"] is allow and result["vehicle_verified"] is False
                assert result["helper_version"] == version and set(result) == set(disabled)
                wait_board("idle")
            rejected("request_session", action="board")
            with ask_board("current") as active:
                before = wait_board("waiting")
                assert json.loads(call("check_connection"))["status"] == "busy"
                assert wait_board("waiting") == before
            closed = wait_board("closed")
            response = pool.submit(call, "check_connection")
            with listener.accept()[0] as check:
                check.settimeout(3)
                assert check.recv(5, socket.MSG_WAITALL) == b"?RR01"
                check.sendall(b"!RR01" + version.encode())
            assert json.loads(response.result(timeout=5))["status"] == "ready"
            assert wait_board("closed") == closed
            release_board()
    print("MCP connection check passed for version", version, "without USB access")
    # Connection check end

    # Exchanges start
    exchange_path = Path("tests/fixtures/exchanges.csv")
    exchange_bytes = exchange_path.read_bytes()

    def check_exchanges(result):
        assert result["raw_can"] and result["clip_status"] == "elapsed"
        assert not result["fault_count"] and not result["uds_sources"] and not result["candidate_ids"]
        evidence = result["observed_exchanges"]
        assert evidence["count"] == 3 and "Never replay" in evidence["limits"]
        assert "A1B2C3" not in json.dumps(evidence).upper()
        write, read, routine = evidence["selected_20"]
        assert set(write) == {"bus", "request_id", "reply_id", "service", "identifier",
                              "control", "started", "finished", "outcome", "pending", "marker",
                              "marker_delta", "calendar_source", "calendar_delta", "readback"}
        assert write["bus"] == "ms0" and write["request_id"] == "18DA60F1" and write["reply_id"] == "18DAF160"
        assert write["identifier"] == read["identifier"] == "A123"
        assert write["service"] == "2E" and read["service"] == "22"
        assert write["outcome"] == read["outcome"] == "Positive" and write["pending"] == 1
        assert write["readback"] == "Matched" and not read["readback"]
        assert write["marker"] == 1 and abs(write["marker_delta"] - 0.01) < 1e-6
        assert write["calendar_source"] == "ms0 321" and abs(write["calendar_delta"] - 0.35) < 1e-6
        assert write["started"] == 13.51 and write["finished"] == 13.65
        assert routine["bus"] == "hs0" and routine["request_id"] == "720" and routine["reply_id"] == "728"
        assert routine["service"] == "31" and routine["outcome"] == "Negative 31"
        return evidence

    with subprocess.Popen([helper, "--raw", str(exchange_path)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        observed = check_exchanges(json.loads(call("diagnose_session")))
        # Inline tools only interpret responses. Passing the same CSV inline
        # must neither invoke raw exchange detection nor replace a shared log.
        inline = json.loads(call("analyze_capture", log=exchange_bytes.decode()))
        assert "observed_exchanges" not in inline
        rejected("analyze_capture", log=exchange_bytes.decode(), raw=True)
        assert observed == check_exchanges(json.loads(call("diagnose_session")))

    with launch_board_helper() as proc:
        initialize_board()
        with ask_board("timeline") as peer:
            assert "No operator-selected log" in call("diagnose_session")
            reply_board(peer, exchange_bytes, 1)
            wait_board("ready", capture=True, raw=True)
            assert observed == check_exchanges(json.loads(call("diagnose_session")))
            release_board()
            assert "No operator-selected log" in call("diagnose_session")
            assert peer.recv(1) == b""
        with ask_board("current") as peer:
            # Exercise the report cap with repeated synthetic routine replies.
            rows = [exchange_bytes.splitlines(keepends=True)[0]]
            for i in range(25):
                for ms, frame in [(1, "720,00000000,043101B987"), (2, "728,00000000,037F3131")]:
                    us = i * 1000000 + ms * 1000
                    rows.append(f"{us},{us},hs0,{frame}\n".encode())
            reply_board(peer, b"".join(rows) + b"25000000,,end,stopped,,\n", 1)
            wait_board("ready", capture=True, raw=True)
            evidence = json.loads(call("diagnose_session"))["observed_exchanges"]
            assert evidence["count"] == 25 and len(evidence["selected_20"]) == 20
            assert evidence["selected_20"][-1]["started"] == 19.001
            release_board()
    print("MCP raw exchange timing, readback, timeline approval, revocation and report cap passed")
    # Exchanges end

    # Readiness29 start
    readiness_path = Path("tests/fixtures/readiness29.log")
    readiness_bytes = readiness_path.read_bytes()
    shifted_support = readiness_bytes.replace(b"064140800C0000", b"064140800C0001", 1)
    assert shifted_support != readiness_bytes

    def check_readiness(report):
        assert report["scan_outcome"]["operation"] == "readiness29"
        assert not report["fault_count"] and not report["obd_last_reported_counts"]
        assert not report["profile_candidates"] and not report["obd_telemetry"]
        assert {"obd29", "telemetry29", "fault29"}.isdisjoint(report)
        evidence = report["readiness29"]
        assert evidence["limits"] and any("freeze frame" in line for line in report["next_checks"])
        assert len(evidence["sources"]) == 2
        rows = {r["source"]: r for r in evidence["sources"]}
        first, second = rows["hs0 18DAF110"], rows["hs0 18DAF118"]
        assert first["family"] == "Compression" and first["mil"] is True and first["dtc_count"] == 2
        assert first["warm_ups"] == 4 and first["distance_km"] == 123
        assert first["mil_minutes"] == 7 and first["clear_minutes"] == 240
        assert first["this_cycle"] and isinstance(first["notes"], list)
        for label in ["Boost pressure", "Particulate filter"]:
            assert any(label in line for line in first["since_clear"])
        assert second["family"] == "Spark" and second["mil"] is False and second["dtc_count"] == 0
        assert all(second[k] is None for k in ["warm_ups", "distance_km", "mil_minutes", "clear_minutes"])
        assert not second["this_cycle"]
        return evidence

    with subprocess.Popen([helper, "--capture", str(readiness_path)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        rejected("request_session", action="readiness29")
        saved_readiness = check_readiness(json.loads(call("diagnose_session")))
        assert check_readiness(json.loads(call("analyze_capture", log=readiness_bytes.decode()))) == saved_readiness
        assert "readiness29" not in json.loads(call("analyze_capture", log=shifted_support.decode()))

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "readiness29" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(pid=1), dict(address=0x18DB33F1), dict(serial=True),
                      dict(confirmed=True), dict(command="01 01"), dict(path=str(readiness_path))]:
            rejected("request_session", action="readiness29", **extra)
        wait_board("idle")
        with ask_board("readiness29") as peer:
            rejected("request_session", action="obd29")
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        for action, flags in [("readiness29", 2), ("readiness29", 0), ("current", 2)]:
            with ask_board(action) as peer:
                reply_board(peer, readiness_bytes, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == action and state["synthetic"] == bool(flags & 2)
                result = json.loads(call("diagnose_session"))
                assert result["app_session"] == state and not result["raw_can"]
                assert check_readiness(result) == saved_readiness
                rejected("request_session", action="fault29")
                release_board()
                assert peer.recv(1) == b""
                assert "No operator-selected log" in call("diagnose_session")
        for flags, body in [
            (0, shifted_support), (1, readiness_bytes), (3, readiness_bytes), (4, readiness_bytes), (0, b"\xff"),
            (0, Path("tests/fixtures/obd29.log").read_bytes()),
            (2, Path("tests/fixtures/telemetry29.log").read_bytes()),
            (0, Path("tests/fixtures/fault29.log").read_bytes()),
            (0, readiness_bytes.replace(b"readiness29", b"obd29")), (0, readiness_bytes.replace(b"hs0", b"ms0")),
            (0, readiness_bytes.replace(b'"incomplete":false', b'"incomplete":true')),
            (2, readiness_bytes.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
            (0, readiness_bytes.replace(b"18DAF110", b"18DAF118", 1)), (2, readiness_bytes[:-1]),
        ]:
            with ask_board("readiness29") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("readiness29") as peer:
            peer.sendall(bytes([0]) + (16385).to_bytes(4, "big"))
            wait_board("closed")
        for action in ["obd29", "telemetry29", "fault29", "vin29", "survey"]:
            with ask_board(action) as peer:
                reply_board(peer, readiness_bytes, 2)
                wait_board("closed")
        release_board()
    print("MCP 29-bit readiness, lamp and counts by source, authorization and release passed")
    # Readiness29 end

    # Vin29 start
    vin29_path = Path("tests/fixtures/vin29.log")
    vin29_body = vin29_path.read_bytes()
    changed_vin = vin29_body.replace(b"2241313233343536", b"2241313233343537", 1)
    assert changed_vin != vin29_body

    def check_vin29(report):
        assert report["scan_outcome"]["operation"] == "vin29"
        evidence = report["vin_search"]
        assert evidence["step"] is None and evidence["source"] == "hs0 18DAF110"
        assert evidence["profile"]["year"] == 2008 and evidence["profile"]["engine"] == "3.6 TDV8"
        assert report["profile_candidates"] == [evidence["profile"]]
        assert report["packet_count"] == 6 and report["fault_count"] == 0
        assert not report["calibrations"] and "sdd_candidates" not in report

    with subprocess.Popen([helper, "--capture", str(vin29_path)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        rejected("request_session", action="vin29")
        check_vin29(json.loads(call("diagnose_session")))
        bad = json.loads(call("analyze_capture", log=changed_vin.decode()))
        assert bad["vin_search"]["profile"] is None and not bad["profile_candidates"]

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "vin29" in tool["description"] and "full VIN" in tool["description"]
        assert set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(vin="SALLMAM738A123456"), dict(address=0x18DB33F1), dict(serial=True),
                      dict(confirmed=True), dict(command="09 02"), dict(path=str(vin29_path))]:
            rejected("request_session", action="vin29", **extra)
        wait_board("idle")
        with ask_board("vin29") as peer:
            rejected("request_session", action="identify")
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        for action, flags in [("vin29", 2), ("vin29", 0), ("current", 2)]:
            with ask_board(action) as peer:
                reply_board(peer, vin29_body, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == action and state["synthetic"] == bool(flags & 2)
                result = json.loads(call("diagnose_session"))
                assert result["app_session"] == state and not result["raw_can"]
                check_vin29(result)
                rejected("request_session", action="cal29")
                release_board()
                assert peer.recv(1) == b""
                assert "No operator-selected log" in call("diagnose_session")
        for flags, body in [
            (0, changed_vin), (1, vin29_body), (3, vin29_body), (4, vin29_body), (0, b"\xff"),
            (0, Path("tests/fixtures/identify.log").read_bytes()),
            (2, Path("tests/fixtures/cal29.log").read_bytes()),
            (0, vin29_body.replace(b"vin29", b"identify")), (0, vin29_body.replace(b"hs0", b"ms0")),
            (0, vin29_body.replace(b"06490014", b"06490054")),
            (0, vin29_body.replace(b'"incomplete":false', b'"incomplete":true')),
            (2, vin29_body.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
            (0, vin29_body[:vin29_body.index(b"(5.010000)")]), (2, vin29_body[:-1]),
        ]:
            with ask_board("vin29") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("vin29") as peer:
            peer.sendall(bytes([0]) + (4097).to_bytes(4, "big"))
            wait_board("closed")
        for action in ["identify", "cal29", "obd29", "survey"]:
            with ask_board(action) as peer:
                reply_board(peer, vin29_body, 2)
                wait_board("closed")
        release_board()
    print("MCP 29-bit VIN recheck, separate UDS and calibration grants, cancellation and release passed")
    # Vin29 end

    # DS2 requests start
    # Emulate fresh responses on the local socket only. Give the heater
    # fixture a separate identification exchange before its count read.
    body_rows = list(map(json.loads, Path("tests/fixtures/body.jsonl").read_text().splitlines()))
    heater_rows = list(map(json.loads, Path("tests/fixtures/ahcm.jsonl").read_text().splitlines()))
    def ds2_reply(rows):
        return "\n".join(map(json.dumps, [dict(rows[0], origin="recording"), *rows[1:]])).encode()

    replies = {
        "body": ds2_reply(body_rows),
        "heater": ds2_reply([heater_rows[0], *body_rows[1:5],
                             *[dict(row, t=row["t"] + 1) for row in heater_rows[1:]]]),
        "parking": parking_trace().encode(),
    }
    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "DS2" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for action, payload in replies.items():
            assert action in tool["description"]
            for extra in [dict(module="BPM"), dict(pin=8), dict(address=237), dict(serial=True),
                          dict(confirmed=True), dict(command="clear"), dict(path="body.jsonl"),
                          dict(reference=payload.decode()), dict(data="00")]:
                rejected("request_session", action=action, **extra)
            wait_board("idle")
            with ask_board(action) as peer:
                rejected("request_session", action="current")
                rejected("inspect_packets", offset=0)
                assert "No operator-selected log" in call("diagnose_session")
                reply_board(peer, payload, 0)
                status = wait_board("ready", capture=True)
                assert status["action"] == action and not status["synthetic"]
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == status and not report["raw_can"]
                assert not report["fault_count"] and not report["profile_candidates"]
                assert bool(report["body_memory"]) == (action == "body")
                assert bool(report["heater_ds2_label"]) == (action == "heater")
                assert bool(report["parking_aid_candidates"]) == (action == "parking")
                if action == "body":
                    assert report["body_memory"]["module"] == "BPM"
                    assert report["body_memory"]["origin"] == "recording"
                    assert len(report["body_memory"]["faults"]) == 2
                elif action == "heater":
                    assert [f["code"] for f in report["heater_fault_candidates"]] == ["0x0608", "0x0B04"]
                else:
                    assert report["parking_aid_candidates"][2].endswith("slot 18 · 40 · present bit")
                rejected("request_session", action="freeze")
                release_board()
                assert peer.recv(1) == b""
            assert "No operator-selected log" in call("diagnose_session")
            invalid = [(flag, payload) for flag in (1, 2, 3)]
            invalid += [(0, data) for other, data in replies.items() if action != other]
            invalid += [(0, payload.replace(b"recording", label))
                        for label in (b"incomplete", b"synthetic", b"reference")]
            invalid += [(0, payload.rsplit(b"\n", 1)[0]), (0, b"\xff"), (0, fixture.read_bytes())]
            for flags, data in invalid:
                with ask_board(action) as peer:
                    reply_board(peer, data, flags)
                    wait_board("closed")
            with ask_board(action) as peer:
                peer.sendall(bytes([0]) + (65537).to_bytes(4, "big"))
                wait_board("closed")
            release_board()
    print("MCP DS2 heater, parking aid and body approvals, result isolation and release passed")
    # DS2 requests end

    # Scale29 start
    def check_scale29():
        import math

        snapshot = Path("tests/fixtures/scale29.log").read_text()
        engine, zero, absent, extra = [f"hs0 18DAF1{x}" for x in ["10", "18", "19", "1A"]]
        override = {
            "0B": dict(scale_pid="4F", selector=77, basis="override", maximum=770, unit="kPa", sampled=True),
            "10": dict(scale_pid="50", selector=100, basis="override", maximum=1000, unit="g/s", sampled=True),
        }
        expected = {"MAP kPa (PID 4F)": 127 * 770 / 255, "MAF g/s (PID 50)": 58000 * 1000 / 65535}
        defaults = {"MAP kPa (default scale)": 127, "MAF g/s (default scale)": 580}
        # Repeat the same raw pressure and airflow under three different sets
        # of scale evidence. A fourth address supplies only scale replies.
        head, *frames = snapshot.splitlines()
        assert len(frames) == 12
        plan = [r.split("#")[1] for r in frames]
        rows = [head.replace("obd29", "telemetry29")]
        for n, data in enumerate(plan[:5] + plan[5:7] * 16 + plan[7:], 1):
            pid = data[4:6]
            row = f"({n}.000000)"
            rows.append(f"{row} {engine}#{data}")
            blank = data[:6] + "00000000AA" if pid in ("4F", "50") else data
            rows.append(f"{row} {zero}#{blank}")
            if pid in ("00", "0B", "10"):
                rows.append(f"{row} {absent}#{data.replace('00210001', '00210000')}")
            if pid not in ("0B", "10"):
                rows.append(f"{row} {extra}#{data.replace('00210001', '00000001')}")
        recording = "\n".join(rows) + "\n"

        for action, log in [("obd29", snapshot), ("telemetry29", recording)]:
            view = json.loads(call("analyze_capture", log=log))[action]
            assert view["scales"][engine] == override
            assert "use default scales" not in view["limits"]
            samples = [v for v in view["samples"] if v["source"] == engine]
            assert len(samples) == (2 if action == "obd29" else 32)
            for i, sample in enumerate(samples):
                assert sample["signal"] == list(expected)[i % 2]
                assert math.isclose(sample["value"], expected[sample["signal"]])
            if action == "telemetry29":
                assert set(view["series"]) == {engine, zero, absent}
                assert set(view["series"][engine]) == set(expected)
                assert all(len(v) == 16 for v in view["series"][engine].values())
                for source, code, basis in [(zero, 0, "zero_default"), (absent, None, "not_advertised")]:
                    assert view["scales"][source] == {
                        k: dict(v, basis=basis, selector=code, maximum=255 if k == "0B" else 655.35)
                        for k, v in override.items()
                    }
                    assert set(view["series"][source]) == set(defaults)
                    for key, series in view["series"][source].items():
                        assert len(series) == 16 and all(value == defaults[key] for t, value in series)
                assert view["scales"][extra] == {k: dict(v, sampled=False) for k, v in override.items()}
            with ask_board(action) as peer:
                reply_board(peer, log.encode(), 2)
                assert wait_board("ready", capture=True)["synthetic"]
                assert json.loads(call("diagnose_session"))[action] == view
                release_board()
            for before, after in [("06414F0000004D", "06414F0000004E"), ("06415064000000", "06415064000100")]:
                changed = log.replace(before, after, 1)
                assert changed != log
                bad = json.loads(call("analyze_capture", log=changed))
                assert action not in bad and not bad["channels_count_min_max"]
                with ask_board(action) as peer:
                    reply_board(peer, changed.encode(), 2)
                    wait_board("closed")
                release_board()

    with launch_board_helper() as proc:
        initialize_board()
        check_scale29()
    print("MCP 29-bit scale evidence, mixed sources, changed replies and grant isolation passed")
    # Scale29 end

    # Telemetry29 start
    recording_path = Path("tests/fixtures/telemetry29.log")
    recording = recording_path.read_bytes()
    shifted = recording.replace(b"06410000300000", b"06410000380000", 1)
    assert shifted != recording

    def check_telemetry29(report):
        assert report["scan_outcome"]["operation"] == "telemetry29"
        assert not report["obd_telemetry"] and "obd29" not in report and "fault29" not in report
        data = report["telemetry29"]
        source = "hs0 18DAF110"
        assert data["sources"] == {source: "00300000"}
        assert data["support_masks"] == {source: {"00": "00300000"}}
        assert data["point_fields"] == ["time_seconds", "value"]
        assert data["scales"] == {source: {"0B": dict(
            scale_pid="4F", selector=None, basis="not_advertised", maximum=255, unit="kPa", sampled=True
        )}}
        assert len(data["samples"]) == 36
        assert data["series"] == {source: {
            "MAP kPa (default scale)": [[(28 + i * 28) / 10, 150 + i] for i in range(18)],
            "RPM": [[(42 + i * 28) / 10, 1800 + 10 * i] for i in range(18)],
        }}

    for option in ["--capture", "--raw"]:
        with subprocess.Popen([helper, option, str(recording_path)], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as proc:
            initialize_board()
            rejected("request_session", action="telemetry29")
            report = json.loads(call("diagnose_session"))
            if option == "--raw":
                assert "telemetry29" not in report
                continue
            check_telemetry29(report)
            check_telemetry29(json.loads(call("analyze_capture", log=recording.decode())))
            assert "telemetry29" not in json.loads(call("analyze_capture", log=shifted.decode()))
            # A second reply address advertises only RPM. Keep its samples separate.
            rows = []
            for row in recording.decode().splitlines():
                rows.append(row)
                if "#064100" in row or "#04410C" in row:
                    other = row.replace("18DAF110", "18DAF118").replace("0) hs0", "1) hs0")
                    rows.append(other.replace("00300000", "00100000").replace("04410C1C20", "04410C1C24"))
            paired = json.loads(call("analyze_capture", log="\n".join(rows) + "\n"))["telemetry29"]
            assert paired["series"]["hs0 18DAF110"]["RPM"][0] == [4.2, 1800]
            series = paired["series"]["hs0 18DAF118"]
            assert set(series) == {"RPM"} and len(series["RPM"]) == 18 and series["RPM"][0] == [4.200001, 1801]

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "telemetry29" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(pid=12), dict(address=0x18DAF110), dict(raw=True), dict(confirmed=True),
                      dict(command="write"), dict(serial=True), dict(path=str(recording_path)), dict(rounds=9)]:
            rejected("request_session", action="telemetry29", **extra)
        wait_board("idle")
        with ask_board("telemetry29"):
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        for action, flags in [("telemetry29", 2), ("telemetry29", 0), ("current", 2)]:
            with ask_board(action) as peer:
                rejected("request_session", action="obd29")
                reply_board(peer, recording, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == action and state["synthetic"] == bool(flags & 2)
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == state and not report["raw_can"]
                check_telemetry29(report)
                if flags == 2:
                    release_board()
                    assert peer.recv(1) == b""
            wait_board("idle" if flags == 2 else "closed")
            assert "No operator-selected log" in call("diagnose_session")
        for flags, body in [
            (1, recording), (3, recording), (4, recording), (0, b"\xff"), (2, shifted),
            (0, Path("tests/fixtures/obd29.log").read_bytes()),
            (0, Path("tests/fixtures/obd-telemetry.log").read_bytes()),
            (0, recording.replace(b"telemetry29", b"obd29")), (0, recording.replace(b"hs0", b"ms0")),
            (0, recording.replace(b"18DAF110", b"7E8")), (2, recording[:-47]),
            (0, recording.replace(b'"incomplete":false', b'"incomplete":true')),
            (2, recording.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
            (0, recording + b"(60) hs0 7E8#04410C0C80\n"),
        ]:
            with ask_board("telemetry29") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("telemetry29") as peer:
            peer.sendall(bytes([0]) + (16385).to_bytes(4, "big"))
            wait_board("closed")
        for action in ["obd29", "telemetry", "fault29", "survey"]:
            with ask_board(action) as peer:
                reply_board(peer, recording, 2)
                wait_board("closed")
        release_board()
    print("MCP 29-bit telemetry, per-source series, separate grant checks and release passed")
    # Telemetry29 end

    # OBD29 start
    emissions_path = Path("tests/fixtures/obd29.log")
    emissions = emissions_path.read_bytes()
    shifted_mask = emissions.replace(b"06410018310000", b"06410018310001", 1)
    assert shifted_mask != emissions

    def check_emissions(report):
        assert report["scan_outcome"]["operation"] == "obd29"
        assert not report["obd_telemetry"] and not report["calibrations"]
        evidence = report["obd29"]
        engine, second = "hs0 18DAF110", "hs0 18DAF118"
        assert evidence["sources"] == {engine: "18310000", second: "00180000"}, evidence
        assert evidence["scales"] == {engine: {
            "0B": dict(scale_pid="4F", selector=None, basis="not_advertised", maximum=255, unit="kPa", sampled=True),
            "10": dict(scale_pid="50", selector=None, basis="not_advertised", maximum=655.35, unit="g/s", sampled=True),
        }}
        assert [(v["source"], v["time"], v["signal"], v["value"]) for v in evidence["samples"]] == [
            (engine, 2.8, "Engine load %", 80), (engine, 4.2, "Coolant °C", 80),
            (engine, 5.6, "MAP kPa (default scale)", 166), (engine, 7, "RPM", 1800),
            (second, 7.000001, "RPM", 1801), (second, 8.4, "Speed km/h", 72),
            (engine, 9.8, "MAF g/s (default scale)", 50),
        ], evidence

    for option in ["--capture", "--raw"]:
        with subprocess.Popen([helper, option, str(emissions_path)], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as proc:
            initialize_board()
            rejected("request_session", action="obd29")
            report = json.loads(call("diagnose_session"))
            if option == "--capture":
                check_emissions(report)
                check_emissions(json.loads(call("analyze_capture", log=emissions.decode())))
                assert "obd29" not in json.loads(call("analyze_capture", log=shifted_mask.decode()))
            else:
                assert "obd29" not in report

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "obd29" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(pid=12), dict(address=0x18DAF110), dict(raw=True), dict(confirmed=True),
                      dict(command="write"), dict(serial=True), dict(path=str(emissions_path))]:
            rejected("request_session", action="obd29", **extra)
        wait_board("idle")
        with ask_board("obd29"):
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        for action, flags in [("obd29", 2), ("obd29", 0), ("current", 2)]:
            with ask_board(action) as peer:
                rejected("request_session", action="telemetry")
                reply_board(peer, emissions, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == action and state["synthetic"] == bool(flags & 2)
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == state and not report["raw_can"]
                check_emissions(report)
                if flags == 2:
                    release_board()
                    assert peer.recv(1) == b""
            wait_board("idle" if flags == 2 else "closed")
            assert "No operator-selected log" in call("diagnose_session")
        for flags, body in [
            (1, emissions), (3, emissions), (4, emissions), (0, b"\xff"), (2, shifted_mask),
            (0, Path("tests/fixtures/obd-calibration.log").read_bytes()),
            (0, Path("tests/fixtures/obd-telemetry.log").read_bytes()),
            (0, emissions.replace(b"obd29", b"scan")), (0, emissions.replace(b"hs0", b"ms0")),
            (0, emissions.replace(b"18DAF110", b"7E8")), (2, emissions[:-47]),
            (0, emissions.replace(b'"incomplete":false', b'"incomplete":true')),
            (2, emissions.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
            (0, emissions + b"(12) hs0 7E8#04410C0C80\n"),
        ]:
            with ask_board("obd29") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("obd29") as peer:
            peer.sendall(bytes([0]) + (16385).to_bytes(4, "big"))
            wait_board("closed")
        for action in ["freeze", "telemetry", "calibration", "survey"]:
            with ask_board(action) as peer:
                reply_board(peer, emissions, 2)
                wait_board("closed")
    print("MCP 29-bit emissions scope, masks, samples, validation and revocation passed")
    # OBD29 end

    # FAULT29 start
    fault_read_path = Path("tests/fixtures/fault29.log")
    fault_read = fault_read_path.read_bytes()
    shifted_mask = fault_read.replace(b"06410018310000", b"06410018310001", 1)
    assert shifted_mask != fault_read

    def check_fault_read(report):
        assert report["scan_outcome"]["operation"] == "fault29"
        assert not report["obd_telemetry"] and not report["calibrations"]
        evidence = report["fault29"]
        engine, second = "hs0 18DAF110", "hs0 18DAF118"
        assert "obd29" not in report and evidence["limits"]
        assert evidence["sources"] == {
            engine: dict(mask="18310000", stored=3, pending=1, permanent=1),
            second: dict(mask="00180000", stored=0, pending=0, permanent=None),
        }, evidence
        assert evidence["codes"][engine]["stored"] == ["P0299", "P0234", "P0101"]
        assert evidence["codes"][second] == dict(stored=[], pending=[], permanent=None)
        assert evidence["refusals"] == {}
        assert report["fault_count"] == 5
        assert {(f["source"], f["service"], f["code"]) for f in report["faults"]} == {
            (engine, 0x43, "P0299"), (engine, 0x43, "P0234"), (engine, 0x43, "P0101"),
            (engine, 0x47, "P0299"), (engine, 0x4A, "P0234")
        }, report

    for option in ["--capture", "--raw"]:
        with subprocess.Popen([helper, option, str(fault_read_path)], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as proc:
            initialize_board()
            rejected("request_session", action="fault29")
            report = json.loads(call("diagnose_session"))
            if option == "--capture":
                check_fault_read(report)
                check_fault_read(json.loads(call("analyze_capture", log=fault_read.decode())))
                assert "fault29" not in json.loads(call("analyze_capture", log=shifted_mask.decode()))
            else:
                assert "fault29" not in report

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "fault29" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(pid=12), dict(address=0x18DAF110), dict(raw=True), dict(confirmed=True),
                      dict(command="write"), dict(serial=True), dict(path=str(fault_read_path))]:
            rejected("request_session", action="fault29", **extra)
        wait_board("idle")
        with ask_board("fault29"):
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        for action, flags in [("fault29", 2), ("fault29", 0), ("current", 2)]:
            with ask_board(action) as peer:
                rejected("request_session", action="obd29")
                reply_board(peer, fault_read, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == action and state["synthetic"] == bool(flags & 2)
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == state and not report["raw_can"]
                check_fault_read(report)
                if flags == 2:
                    release_board()
                    assert peer.recv(1) == b""
            wait_board("idle" if flags == 2 else "closed")
            assert "No operator-selected log" in call("diagnose_session")
        for flags, body in [
            (0, Path("tests/fixtures/obd29.log").read_bytes()),
            (0, fault_read.replace(b"#210101",b"#220101")),
            (0, fault_read.replace(b"#10084303",b"#10084304")),
            (1, fault_read), (3, fault_read), (4, fault_read), (0, b"\xff"), (2, shifted_mask),
            (0, Path("tests/fixtures/obd-calibration.log").read_bytes()),
            (0, Path("tests/fixtures/obd-telemetry.log").read_bytes()),
            (0, fault_read.replace(b"fault29", b"scan")), (0, fault_read.replace(b"hs0", b"ms0")),
            (0, fault_read.replace(b"18DAF110", b"7E8")), (2, fault_read[:-47]),
            (0, fault_read.replace(b'"incomplete":false', b'"incomplete":true')),
            (2, fault_read.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
            (0, fault_read + b"(12) hs0 7E8#04410C0C80\n"),
        ]:
            with ask_board("fault29") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("fault29") as peer:
            peer.sendall(bytes([0]) + (131073).to_bytes(4, "big"))
            wait_board("closed")
        for action in ["obd29", "freeze", "telemetry", "calibration", "survey"]:
            with ask_board(action) as peer:
                reply_board(peer, fault_read, 2)
                wait_board("closed")
    print("MCP 29-bit fault read scope, masks, sources, validation and revocation passed")
    # FAULT29 end

    # OBD calibration start
    for operation, filename, other, engine, gearbox, limit in [
        ("calibration", "obd-calibration.log", "cal29.log", "hs0 7E8", "hs0 7E9", 16384),
        ("cal29", "cal29.log", "obd-calibration.log", "hs0 18DAF110", "hs0 18DAF118", 32768),
    ]:
        calibration_path = Path("tests/fixtures") / filename
        calibration = calibration_path.read_bytes()
        changed_id = calibration.replace(b"22452D4100000044", b"22452D4300000044", 1)
        assert changed_id != calibration

        def check_calibrations(report):
            assert report["scan_outcome"]["operation"] == operation
            assert not report["channels_count_min_max"] and not report["obd_telemetry"]
            assert report["fault_count"] == report["obd_frame_count"] == 0
            assert report["freeze_frame_count"] == report["module_part_count"] == 0
            assert len(report["calibrations"]) == 2
            rows = {r["source"]: r for r in report["calibrations"]}
            assert all(r["mask"] == "14000000" and r["paired"] for r in rows.values())
            assert rows[engine]["identifiers"] == ["DEMO-ENGINE-A", "DEMO-ENGINE-B"]
            assert rows[engine]["cvns"] == ["12345678", "ABCDEF01"]
            assert rows[gearbox]["identifiers"] == ["DEMO-GEARBOX"]
            assert rows[gearbox]["cvns"] == ["00001234"]
            assert "authenticity" in report["calibration_limits"]
            assert any("Mode 09" in line for line in report["next_checks"])

        with subprocess.Popen([helper, "--capture", str(calibration_path)], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True) as proc:
            initialize_board()
            rejected("request_session", action=operation)
            check_calibrations(json.loads(call("diagnose_session")))
            check_calibrations(json.loads(call("analyze_capture", log=calibration.decode())))
            assert not json.loads(call("analyze_capture", log=changed_id.decode()))["calibrations"]
            # Two verification numbers and one ID from one source must stay independent.
            unequal = calibration.replace(b"0749060100001234",
                f"100B490602000012\n(5.016000) {gearbox}#21340000CAFE0000".encode())
            report = json.loads(call("analyze_capture", log=unequal.decode()))
            rows = {r["source"]: r for r in report["calibrations"]}
            assert rows[engine]["paired"] and not rows[gearbox]["paired"]
            assert rows[gearbox]["identifiers"] == ["DEMO-GEARBOX"]
            assert rows[gearbox]["cvns"] == ["00001234", "0000CAFE"]
            assert any("unpaired" in line for line in report["next_checks"])

        with launch_board_helper() as proc:
            initialize_board()
            tool, = [t for t in check_catalog() if t["name"] == "request_session"]
            assert operation in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
            for extra in [dict(pid=6), dict(address=0x7DF), dict(raw=True), dict(confirmed=True),
                          dict(command="write"), dict(serial=True), dict(path=str(calibration_path))]:
                rejected("request_session", action=operation, **extra)
            wait_board("idle")
            with ask_board(operation):
                assert "No operator-selected log" in call("diagnose_session")
            wait_board("closed")
            for grant, flags in [(operation, 2), (operation, 0), ("current", 2)]:
                with ask_board(grant) as peer:
                    rejected("request_session", action="current")
                    rejected("inspect_packets", offset=0)
                    reply_board(peer, calibration, flags)
                    state = wait_board("ready", capture=True)
                    assert state["action"] == grant and state["synthetic"] == bool(flags & 2)
                    report = json.loads(call("diagnose_session"))
                    assert report["app_session"] == state and not report["raw_can"]
                    check_calibrations(report)
                    rejected("request_session", action="telemetry")
                    if flags == 2:
                        release_board()
                        assert peer.recv(1) == b""
                wait_board("idle" if flags == 2 else "closed")
                assert "No operator-selected log" in call("diagnose_session")
            for flags, body in [
                (0, (calibration_path.parent / other).read_bytes()),
                (0, Path("tests/fixtures/fault29.log").read_bytes()),
                (0, Path("tests/fixtures/obd29.log").read_bytes()),
                (1, calibration), (3, calibration), (0, b"\xff"), (2, changed_id),
                (0, Path("tests/fixtures/obd-freeze.log").read_bytes()),
                (0, Path("tests/fixtures/obd-telemetry.log").read_bytes()),
                (0, calibration.replace(operation.encode(), b"scan")),
                (0, calibration.replace(b"hs0", b"ms0")),
                (2, calibration.replace(b"490014000000", b"490010000000", 1)),
                (0, calibration.replace(b'"incomplete":false', b'"incomplete":true')),
                (2, calibration.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
                (0, calibration + b"(9) hs0 7E8#04410C0C80\n"),
            ]:
                with ask_board(operation) as peer:
                    reply_board(peer, body, flags)
                    wait_board("closed")
            with ask_board(operation) as peer:
                peer.sendall(bytes([0]) + (limit+1).to_bytes(4, "big"))
                wait_board("closed")
            for action in ["freeze", "telemetry", "survey", "fault29", "obd29"]:
                with ask_board(action) as peer:
                    reply_board(peer, calibration, 2)
                    wait_board("closed")
    print("MCP calibration support masks for 11 and 29 bits, pairing, identifier recheck, scope and release passed")
    # OBD calibration end

    # OBD freeze start
    frozen_path = Path("tests/fixtures/obd-freeze.log")
    frozen = frozen_path.read_bytes()
    partial_freeze = b"\n".join(frozen.splitlines()[:-1])

    def check_frozen(report, action="freeze", source="hs0 7E8"):
        assert report["scan_outcome"]["operation"] == action
        assert report["obd_frame_count"] == 1 and not report["obd_last_reported_counts"]
        assert report["freeze_frame_count"] == report["fault_count"] == 0
        assert not report["channels_count_min_max"] and not report["uds_sources"]
        frame, = report["obd_frames"]
        assert frame["verified"] and not frame["issue"]
        assert (frame["source"], frame["number"], frame["code"]) == (source, 0, "P0234")
        values = {row["signal"]: row["value"] for row in frame["readings"]}
        assert len(values) == 6 and values["RPM"] == 1800 and values["MAP kPa"] == 165

    with subprocess.Popen([helper, "--capture", str(frozen_path)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        rejected("request_session", action="freeze")
        check_frozen(json.loads(call("diagnose_session")))
        check_frozen(json.loads(call("analyze_capture", log=frozen.decode())))
        partial = json.loads(call("analyze_capture", log=partial_freeze.decode()))
        unlinked, = partial["obd_frames"]
        assert not unlinked["verified"] and unlinked["code"] is None and unlinked["issue"]
        assert len(unlinked["readings"]) == 6 and not partial["channels_count_min_max"]

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "freeze" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(pid=12), dict(address=0x7DF), dict(raw=True), dict(confirmed=True),
                      dict(command="clear"), dict(frame=1), dict(serial=True)]:
            rejected("request_session", action="freeze", **extra)
        wait_board("idle")
        with ask_board("freeze"):
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        for flags in [2, 0]:
            with ask_board("freeze") as peer:
                rejected("request_session", action="current")
                rejected("inspect_packets", offset=0)
                reply_board(peer, frozen, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == "freeze" and state["synthetic"] == bool(flags & 2)
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == state and not report["raw_can"]
                check_frozen(report)
                rejected("request_session", action="freeze")
                if flags == 2:
                    release_board()
                    assert peer.recv(1) == b""
            wait_board("idle" if flags == 2 else "closed")
            assert "No operator-selected log" in call("diagnose_session")
        for flags, body in [
            (1, frozen), (3, frozen), (0, b"\xff"), (2, partial_freeze),
            (0, fixture.read_bytes()), (0, Path("tests/timeline.csv").read_bytes()),
            (0, frozen.replace(b"freeze", b"scan")), (2, frozen.replace(b"hs0", b"ms0")),
            (0, frozen.replace(b"4202000234", b"4202000235", 1)),
            (0, frozen.replace(b'"incomplete":false', b'"incomplete":true')),
            (0, frozen + b"(13) hs0 7E8#04410C0C80\n"),
        ]:
            with ask_board("freeze") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("freeze") as peer:
            peer.sendall(bytes([0]) + (4097).to_bytes(4, "big"))
            wait_board("closed")
    print("OBD freeze frame isolation, trigger recheck, fresh approval and release passed")
    extended = Path("tests/fixtures/freeze29.log").read_bytes()
    with launch_board_helper() as proc:
        initialize_board()
        rejected("request_session", action="freeze29", frame=1)
        with ask_board("freeze29") as peer:
            reply_board(peer, extended, 2)
            state = wait_board("ready", capture=True)
            assert state["action"] == "freeze29" and state["synthetic"]
            check_frozen(json.loads(call("diagnose_session")), "freeze29", "hs0 18DAF110")
            release_board()
        for action, body in [
            ("freeze", extended), ("freeze29", frozen),
            ("freeze29", extended.replace(b"4202000234", b"4202000235", 1)),
            ("freeze29", extended.replace(b"18DAF110", b"18DAF118", 1)),
            ("freeze29", extended.replace(b"420C00", b"420C01")),
            ("freeze29", extended.replace(b"04420B", b"04410B")),
            ("freeze29", extended.rstrip()),
        ]:
            with ask_board(action) as peer:
                reply_board(peer, body, 0)
                wait_board("closed")
    print("29-bit freeze frame grant and cross-protocol rejection passed")
    # OBD freeze end

    # OBD telemetry start
    telemetry_path = Path("tests/fixtures/obd-telemetry.log")
    telemetry = telemetry_path.read_bytes()
    short_run = b"\n".join(telemetry.splitlines()[:-1])

    def check_telemetry(report):
        assert report["scan_outcome"]["operation"] == "monitor"
        assert report["obd_frame_count"] == report["fault_count"] == report["freeze_frame_count"] == 0
        assert report["packet_count"] == 37 and "monitor" not in report
        recording = report["obd_telemetry"]
        assert recording["windows"] == 36
        source, = recording["sources"]
        assert source["source"] == "hs0 7E8" and source["mask"] == "08100000"
        assert source["advertised_pids"] == ["0C", "05"]
        assert (source["requested"], source["answered"], source["missing"]) == (36, 36, 0)
        samples = recording["samples"]
        assert [(s["signal"], s["value"]) for s in samples] == [("RPM", 800), ("Coolant °C", 80)] * 18
        assert all(s["source"] == "hs0 7E8" for s in samples)
        assert all(a["time"] < b["time"] for a, b in zip(samples, samples[1:]))

    with subprocess.Popen([helper, "--capture", str(telemetry_path)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        rejected("request_session", action="telemetry")
        check_telemetry(json.loads(call("diagnose_session")))
        check_telemetry(json.loads(call("analyze_capture", log=telemetry.decode())))
        assert json.loads(call("analyze_capture", log=short_run.decode()))["obd_telemetry"] is None

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "telemetry" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(pid=12), dict(address=0x7DF), dict(raw=True), dict(confirmed=True),
                      dict(command="clear"), dict(duration=30), dict(serial=True), dict(key=12)]:
            rejected("request_session", action="telemetry", **extra)
        wait_board("idle")
        with ask_board("telemetry"):
            assert "No operator-selected log" in call("diagnose_session")
        wait_board("closed")
        with ask_board("telemetry") as peer:
            release_board()
            assert peer.recv(1) == b""
        for flags in [2, 0]:
            with ask_board("telemetry") as peer:
                rejected("request_session", action="current")
                rejected("inspect_packets", offset=0)
                reply_board(peer, telemetry, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == "telemetry" and state["synthetic"] == bool(flags & 2)
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == state and not report["raw_can"]
                check_telemetry(report)
                rejected("request_session", action="freeze")
                if flags == 2:
                    release_board()
                    assert peer.recv(1) == b""
            wait_board("idle" if flags == 2 else "closed")
            assert "No operator-selected log" in call("diagnose_session")
        scaled = Path("tests/fixtures/scale11.log").read_bytes()
        with ask_board("telemetry") as peer:
            reply_board(peer, scaled, 2)
            assert wait_board("ready", capture=True)["synthetic"]
            result = json.loads(call("diagnose_session"))["obd_telemetry"]
            primary, secondary = result["sources"]
            assert primary["mask20"] == "00000001" and primary["mask40"] == "00030000"
            assert primary["scale4f"] == "0102034D" and primary["scale50"] == "64000000"
            assert secondary["scale4f"] is None and secondary["scale50"] is None
            assert primary["requested"] == secondary["answered"] == 27
            values = [s["value"] for s in result["samples"]]
            assert len(values) == 54 and values[:4] == [127 * 770 / 255, 127, 58000 * 1000 / 65535, 580]
            release_board()
        for bad in [scaled.replace(b"4F0102034D", b"4F01020300", 1),
                    scaled.replace(b"5064000000", b"5064000001"), b"\n".join(scaled.splitlines()[:-1])]:
            with ask_board("telemetry") as peer:
                reply_board(peer, bad, 2)
                wait_board("closed")
            result = json.loads(call("analyze_capture", log=bad.decode()))
            assert not result["obd_telemetry"] and not result["channels_count_min_max"]
        for flags, body in [
            (1, telemetry), (3, telemetry), (0, b"\xff"), (2, short_run),
            (0, Path("tests/fixtures/obd-freeze.log").read_bytes()),
            (0, Path("tests/fixtures/measurement.log").read_bytes()),
            (2, telemetry.replace(b"hs0", b"ms0")), (0, telemetry.replace(b"monitor", b"scan")),
            (0, telemetry.replace(b"08100000", b"08000000", 1)),
            (0, telemetry + b"(90) hs0 7E8#04410C0C80\n"),
        ]:
            with ask_board("telemetry") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        with ask_board("telemetry") as peer:
            peer.sendall(bytes([0]) + (8193).to_bytes(4, "big"))
            wait_board("closed")
    print("OBD telemetry source masks, sequential readings, approval and revocation passed")
    # OBD telemetry end

    # Address grant start
    address = Path("tests/fixtures/address.log").read_bytes()
    missing_tail = b"\n".join(address.splitlines()[:-1])
    survey_body = Path("tests/survey.log").read_bytes()
    survey_meta = dict(operation="survey", incomplete=True, operator_stop=True, cleanup_uncertain=False,
                       routes_not_reached=[], survey_fault_reads_skipped=["hs0 18DAF118"],
                       discovery_fault_reads_skipped=0, unanswered_windows=0, missing_primary=0,
                       missing_secondary=0)
    partial_survey = b"# rr-scan-v1 " + json.dumps(survey_meta).encode() + b"\n" + survey_body

    def check_address_report(report):
        assert report["scan_outcome"]["operation"] == "address"
        assert not report["scan_outcome"]["incomplete"] and report["fault_count"] == 3
        assert "VIN" in report["address_limits"] and len(report["address_results"]) == 20
        routes = {r["source"]: r for r in report["address_results"]}
        assert len(routes) == 20 and set(routes) == {r["source"] for r in report["route_candidates"]}
        expected = {
            "hs0 18DAF12A": ("PBM", "silent", "empty", 0),
            "hs0 18DAF110": ("PCM", "matched", "records", 1),
            "hs0 18DAF118": ("TCM", "refused", "records", 1),
            "hs0 18DAF119": ("TCCM", "refused", "skipped", None),
            "hs0 18DAF11A": ("RDCM", "silent", "refused", None),
            "hs0 18DAF12B": ("RLM", "matched", "empty", 0),
            "ms0 18DAF180": ("ACM", "silent", "records", 1),
            "ms0 18DAF16D": ("RDUM", "silent", "silent", None),
        }
        for source, wanted in expected.items():
            row = routes[source]
            assert (row["module"], row["identity"], row["fault_response"], row["records"]) == wanted, row
        assert routes["hs0 18DAF118"]["vin_nrc"] == 0x31
        assert routes["hs0 18DAF119"]["vin_nrc"] == 0x22
        assert routes["hs0 18DAF11A"]["fault_nrc"] == 0x11
        assert routes["hs0 18DAF11A"]["vin_nrc"] is None
        replies = {r["source"]:r for r in report["uds_sources"]}
        for source in ("hs0 18DAF118", "ms0 18DAF180", "hs0 18DAF12A"):
            assert not replies[source]["vin_reply"] and replies[source]["module_candidate"] is None
        assert any("without a matching VIN" in msg for msg in report["next_checks"])
        return routes

    with launch_board_helper() as proc:
        initialize_board()
        tool, = [t for t in check_catalog() if t["name"] == "request_session"]
        assert "(address)" in tool["description"] and set(tool["inputSchema"]["properties"]) == {"action"}
        for extra in [dict(address=0x18DA10F1), dict(serial=True), dict(confirmed=True),
                      dict(source="hs0 18DAF110"), dict(command="clear"), dict(raw=True), dict(year=2008)]:
            rejected("request_session", action="address", **extra)
        wait_board("idle")
        check_address_report(json.loads(call("analyze_capture", log=address.decode())))
        assert not json.loads(call("analyze_capture", log=missing_tail.decode()))["address_results"]
        with ask_board("address") as peer:
            rejected("request_session", action="survey")
            rejected("module_evidence", offset=0)
            release_board()
            assert peer.recv(1) == b""
        for flags in [2, 0]:
            with ask_board("address") as peer:
                reply_board(peer, address, flags)
                state = wait_board("ready", capture=True)
                assert state["action"] == "address" and state["synthetic"] == bool(flags & 2)
                report = json.loads(call("diagnose_session"))
                assert report["app_session"] == state and not report["raw_can"]
                routes = check_address_report(report)
                for source in ("hs0 18DAF110", "hs0 18DAF118", "ms0 18DAF180"):
                    evidence = json.loads(call("module_evidence", offset=0, source=source))
                    assert evidence["address_result"] == routes[source]
                    assert evidence["fault_count"] == 1 and "VIN" in evidence["address_limits"]
                rejected("request_session", action="inspection")
                if flags == 2:
                    release_board()
                    assert peer.recv(1) == b""
            wait_board("idle" if flags == 2 else "closed")
            rejected("module_evidence", offset=0)
        for flags, body in [
            (1, address), (3, address), (0, b"\xff"), (2, missing_tail), (2, partial_survey),
            (0, survey_body), (2, Path("tests/fixtures/inspection.log").read_bytes()),
            (0, address.replace(b'"incomplete":false', b'"incomplete":true')),
            (2, address.replace(b'"cleanup_uncertain":false', b'"cleanup_uncertain":true')),
            (0, address.replace(b"hs0", b"ms0")),
            (0, address.replace(b"18DAF110", b"18DAF111")),
            (2, address.replace(b"address", b"survey")),
        ]:
            assert flags & 1 or body != address
            with ask_board("address") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        for action in ["survey", "inspection", "media", "identify"]:
            with ask_board(action) as peer:
                reply_board(peer, address, 2)
                wait_board("closed")
        for wrong in ("survey", "inspection"):
            with ask_board(wrong) as peer:
                reply_board(peer, address.replace(b'"address"', ('"' + wrong + '"').encode()), 2)
                wait_board("closed")
        with ask_board("survey") as peer:
            reply_board(peer, partial_survey, 2)
            assert wait_board("ready", capture=True)["action"] == "survey"
            report = json.loads(call("diagnose_session"))
            assert report["scan_outcome"]["operator_stop"] and not report["address_results"]
            release_board()
    print("MCP address grants, VIN-independent fault replies, incomplete scans and survey separation passed")
    # Address grant end

    detailed = Path('tests/fixtures/inspection.log').read_bytes()
    with launch_board_helper() as proc:
        initialize_board()
        check_catalog()
        rejected("request_session", action="inspection", command="clear")
        rejected("request_session", action="inspection", source="hs0 18DAF110")
        rejected("module_evidence", offset=0)
        with ask_board("inspection") as peer:
            rejected("request_session", action="survey")
            rejected("module_evidence", offset=0)
            reply_board(peer, detailed, 2)
            assert wait_board("ready", capture=True)["action"]=="inspection"
            report = json.loads(call("diagnose_session"))
            assert report["scan_outcome"]["operation"]=="inspection"
            assert report["fault_count"]==3 and report["module_part_count"]==15
            def module(**params):
                return json.loads(call("module_evidence", offset=0, **params))
            overview = module()
            assert overview["source_count"]==4 and overview["next_offset"] is None
            assert overview["app_session"]["synthetic"] and not overview["incomplete_or_damaged"]
            pcm = module(source="hs0 18DAF110", snapshot=0)
            assert pcm["response"]["module_candidate"]=="PCM"
            assert pcm["fault_count"]==1 and pcm["faults"][0]["code"]=="P132B-22"
            assert pcm["part_count"]==5 and pcm["coverage"]["verified"]
            assert pcm["snapshot_count"]==1 and pcm["selected"]["data_hex"]=="05040064"
            assert module(source="ms0 18DAF180", snapshot=0)["selected"]["data_hex"]=="1234AB"
            refused = module(source="hs0 18DAF12B")
            assert not refused["coverage"]["verified"] and refused["snapshot_count"]==0
            assert module(source="hs0 18DAF118")["response"]["last_record_count"] is None
            for bad in [{"snapshot":0}, {"source":"7e8"}, {"source":"hs0 18DAF110","snapshot":1},
                        {"execute":True}, {"source":"hs0 18DAF12B","snapshot":0}]:
                rejected("module_evidence", offset=0, **bad)
            release_board()
            rejected("module_evidence", offset=0)
        with ask_board("inspection") as peer:
            reply_board(peer,detailed.replace(b'"incomplete":false', b'"incomplete":true'),0)
            wait_board("ready", capture=True)
            partial=module(source="hs0 18DAF110")
            assert partial["incomplete_or_damaged"] and not partial["coverage"]["verified"]
        wait_board("closed")
        for flags,body in [(0,fixture.read_bytes()), (1,detailed),(3,detailed),
                           (0,detailed.replace(b"inspection",b"survey")),
                           (0,detailed.replace(b"ms0 18DAF180",b"ms0 7E8"))]:
            with ask_board("inspection") as peer:
                reply_board(peer,body,flags)
                wait_board("closed")
    print("Detailed scan permissions, module evidence, refusals and release passed")

    media = Path('tests/fixtures/media.log').read_bytes()
    with launch_board_helper() as proc:
        initialize_board()
        rejected("request_session", action="media", source="ms0 7AC")
        rejected("request_session", action="media", year=2008)
        with ask_board("media") as peer:
            rejected("request_session", action="inspection")
            reply_board(peer,media,2)
            assert wait_board("ready", capture=True)["action"]=="media"
            report = json.loads(call("diagnose_session"))
            assert report["scan_outcome"]["operation"]=="media"
            assert len(report["route_candidates"])==11 and report["fault_count"]==1
            assert list(report["network_evidence"]["can_by_log_interface"])==["ms0"]
            assert module(source="ms0 72F")["response"]["last_record_count"]==0
            amp=module(source="ms0 7AC")
            assert amp["response"]["module_candidate"]=="AAM"
            assert amp["faults"][0]["code"]=="B1A11-13"
            assert module(source="ms0 7D8")["response"]["module_candidate"] is None
            release_board()
            rejected("module_evidence", offset=0)
        for flags,body in [(0,detailed), (1,media), (3,media),
                           (0,media.replace(b"media",b"inspection")),
                           (0,media.replace(b"72F",b"7AC")),
                           (0,media.replace(b"ms0 7AC",b"hs0 7AC"))]:
            with ask_board("media") as peer:
                reply_board(peer,body,flags)
                wait_board("closed")
        with ask_board("inspection") as peer:
            reply_board(peer,media,0)
            wait_board("closed")
    print("Separate media approval, gateway scope, evidence and revocation passed")

    # A single approved recording spans two local CSV files. Only the normalized
    # bytes reach the helper. Place a marker between frames 90,000 and 90,001.
    clip = Path("tests/timeline.csv").read_bytes()
    header = clip.splitlines(keepends=True)[0]
    labels = ["", "ONE", "TWO", "SIX", "ONE"]
    display = [dict(seconds=16 + 32*i, label=label) for i, label in enumerate(labels)]
    clock = [dict(seconds=t, hhmm=value) for t, value in [(30,"13:58"), (90,"13:59"), (150,"14:00")]]

    def full_timeline():
        rows = bytearray(header)
        texts = [(label or "   ").encode().hex().upper() for label in labels]
        for i in range(160_000):
            if i == 90_000:
                rows.extend(b"89999500,,mark,1,,\n")
            us = 1000*i
            if i % 2:
                flag = "80" if i < 90_000 else "C0"
                frame = f"hs0,00000321,00000100,{flag}{texts[i//32000]}00000000"
            else:
                hm = ("0D3A", "0D3B", "0E00")[i//60000]
                frame = f"ms0,321,00000000,{hm}000000000000"
            rows.extend(f"{us},{4000000000+us},{frame}\n".encode())
        rows.extend(b"160000000,,end,stopped,,\n")
        assert len(rows) > 8 * 1024**2
        return bytes(rows)

    with launch_board_helper() as proc:
        initialize_board()
        for extra in [dict(seconds=180), dict(folder="/tmp"), dict(serial=True),
                      dict(confirmed=True), dict(command="send"), dict(source="ms0 321")]:
            rejected("request_session", action="timeline", **extra)
        with ask_board("timeline") as peer:
            rejected("request_session", action="current")
            rejected("inspect_packets", offset=0)
            reply_board(peer, full_timeline(), 1)
            grant = wait_board("ready", capture=True, raw=True)
            assert grant["action"] == "timeline" and not grant["synthetic"]
            report = json.loads(call("diagnose_session"))
            assert report["raw_can"] and report["clip_status"] == "stopped"
            assert report["packet_count"] == 160_000 and not report["truncated"]
            assert report["timeline"] == dict(hs_frames=80000, ms_frames=80000,
                                               first_seconds=0, last_seconds=159.999)
            assert report["packets_by_source"] == {"hs0 00000321": 80_000, "ms0 321": 80_000}
            assert report["fault_count"] == report["malformed"] == report["responder_count"] == 0
            marker, = report["event_markers"]
            assert marker["number"] == 1 and marker["time"] == 89.9995
            assert marker["compared"] == 2 and marker["changed"] == 1
            assert "hs0 00000321 · mask 4000000000000000" in marker["differences"][0]
            tail = json.loads(call("inspect_packets", offset=159_999))
            assert tail["total"] == 160_000 and tail["packets"][0]["time"] == 159.999
            window = dict(source="hs0 00000321", from_seconds=89.997, to_seconds=90.003)
            page = json.loads(call("inspect_packets", offset=1, **window))
            assert page["total"] == 4 and [p["time"] for p in page["packets"]] == [89.999, 90.001, 90.003]
            assert [p["first_128_bytes"][:2] for p in page["packets"]] == ["80", "C0", "C0"]
            point = json.loads(call("inspect_packets", offset=0, from_seconds=90, to_seconds=90))
            assert point["total"] == 1 and point["packets"][0]["source"] == "ms0 321"
            for bounds in [dict(from_seconds=1), dict(to_seconds=1), dict(from_seconds=-1, to_seconds=0),
                           dict(from_seconds=2, to_seconds=1)]:
                rejected("inspect_packets", offset=0, **bounds)
            reading, = json.loads(call("compare_clock", observations=clock, radius_ms=120))["candidates"]
            assert reading["source"] == "ms0 321" and reading["format"] == "binary HM"
            label, = json.loads(call("compare_display", observations=display, radius_ms=120))["candidates"]
            assert label["source"] == "hs0 00000321" and label["byte_index"] == 1
            rejected("module_evidence", offset=0)
            release_board()
            assert peer.recv(1) == b""
            rejected("inspect_packets", offset=0, **window)
            rejected("compare_clock", observations=clock, radius_ms=120)
        with ask_board("timeline") as peer:
            reply_board(peer, header + b"0,1,ms0,321,00000000,FF\n15000000,,end,elapsed,,\n", 1)
            wait_board("ready", capture=True, raw=True)
            single = json.loads(call("diagnose_session"))
            assert single["clip_status"] == "elapsed" and single["timeline"]["hs_frames"] == 0
            assert any("no recorded frames" in text for text in single["next_checks"])
        wait_board("closed")
        rejected("inspect_packets", offset=0)
        for flags, body in [
            (0, clip), (2, clip), (3, clip), (1, fixture.read_bytes()), (1, media),
            (1, header + b"15000000,,end,elapsed,,\n"), (1, clip + clip),
            (1, clip.replace(b"stopped", b"partial")), (1, clip.replace(b"stopped", b"next")),
            (1, clip.rsplit(b"2000000,,end,", 1)[0]), (1, clip + b"3000000,,end,stopped,,\n"),
            (1, clip.replace(b"mark,1", b"mark,2")), (1, clip.replace(b"950000,", b"800000,")),
            (1, clip.replace(b"2000000,,end", b"200000001,,end")),
            (1, clip.replace(b"00000100,", b"00000000,")), (1, clip.replace(b"1100", b"11GG")),
        ]:
            with ask_board("timeline") as peer:
                reply_board(peer, body, flags)
                wait_board("closed")
        for action, size in [("timeline", 0), ("timeline", 128*1024**2 + 1), ("current", 8*1024**2 + 1)]:
            with ask_board(action) as peer:
                peer.sendall(b"\x01" + size.to_bytes(4, "big"))
                wait_board("closed")
    print("Timeline approval, cross-file markers, time windows, clock, display and release passed")

    # Opt in for the maximum-size transfer on the Mac. The two payloads
    # differ by one frame, and are both below the independent byte limit.
    if os.getenv("RR_TIMELINE_LIMIT_TEST") == "1":
        row = b"100000000,4000000000,hs0,18DAF110,00000100,43123456789ABCDE\n"
        footer = b"180000000,,end,elapsed,,\n"
        with launch_board_helper() as proc:
            initialize_board()
            for extra in [False, True]:
                with ask_board("timeline") as peer:
                    peer.settimeout(20)
                    size = len(header) + (2_000_000 + int(extra)) * len(row) + len(footer)
                    peer.sendall(b"\x01" + size.to_bytes(4,"big") + header)
                    block = row * 10000
                    for _ in range(200):
                        peer.sendall(block)
                    peer.sendall((row if extra else b"") + footer)
                    if extra:
                        wait_board("closed", timeout=45)
                        rejected("inspect_packets", offset=0)
                    else:
                        wait_board("ready", capture=True, raw=True, timeout=45)
                        final = json.loads(call("inspect_packets", offset=1_999_999))
                        assert final["total"] == 2_000_000 and len(final["packets"]) == 1
                        assert final["packets"][0]["source"] == "hs0 18DAF110"
                        release_board()
        print("Maximum recording accepted and first excess frame rejected")


    # Exceed every summary cap, then retrieve the last response in each category.
    long_log = directory / "many.log"
    rows = ["(0) hs0 18DAF110#075902AF132B2209"] * 103 + ["(1) hs0 18DAF110#0762F11154313031"] * 101
    for i in range(35):
        rows += ["(2) hs0 18DAF110#100B5904132B2209",f"(2) hs0 18DAF110#21{i:02X}010504{i:02X}"]
    for i in range(111):
        rows += ["(3) hs0 18DAF110#10085906132B2209", f"(3) hs0 18DAF110#2104{i:02X}"]
    long_log.write_text("\n".join(rows))
    for mode in ["--capture","--raw"]:
        with subprocess.Popen([helper, mode, str(long_log)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
            initialize_board()
            if mode=="--raw":
                rejected("module_evidence",offset=0)
                continue
            offset=0
            counts=[0,0,0,0]
            while offset is not None:
                page=json.loads(call("module_evidence",source="hs0 18DAF110",offset=offset))
                for i,key in enumerate(["faults","parts","snapshots","extended_records"]):
                    assert len(page[key])<=10
                    counts[i]+=len(page[key])
                assert page["next_offset"] in [offset+10,None]
                offset=page["next_offset"]
            assert counts==[103,101,35,111]
            assert page["extended_records"][-1]["raw"] == "046E"
            assert not page["extended_records"][-1]["matched"]
            assert module(source="hs0 18DAF110",snapshot=34)["selected"]["data_hex"]=="050422"
    print("Module evidence reached all faults, parts, snapshots and extended records beyond the summary caps")

    search = Path('tests/fixtures/identify.log')
    evidence = search.read_bytes()
    with subprocess.Popen([helper, "--capture", str(search)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        rejected("request_session", action="identify")
        report = json.loads(call("diagnose_session"))
        assert report["vin_search"]["step"] == 8
        assert report["profile_candidates"][0]["year"] == 2008
        assert "sdd_candidates" not in report
        partial = directory / "incomplete.log"
        partial.write_bytes(evidence.replace(b'"incomplete":false', b'"incomplete":true'))
    with subprocess.Popen([helper, "--capture", str(partial)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as proc:
        initialize_board()
        report = json.loads(call("diagnose_session"))
        assert report["vin_search"]["profile"] is None and not report["profile_candidates"]

    with launch_board_helper() as proc:
        initialize_board()
        rejected("request_session", action="identify", address=0x7e0)
        with ask_board("identify") as peer:
            rejected("request_session", action="survey")
            assert "No operator-selected log" in call("diagnose_session")
            reply_board(peer, evidence, 0)
            assert wait_board("ready", capture=True)["action"] == "identify"
            result = json.loads(call("diagnose_session"))
            assert result["vin_search"]["profile"]["engine"] == "3.6 TDV8"
            assert result["vin_search"]["source"] == "hs0 18DAF110"
            assert result["fault_count"] == 0 and result["scan_outcome"]["unanswered_windows"] == 5
            release_board()
            assert peer.recv(1) == b""
            assert "No operator-selected log" in call("diagnose_session")
        for flags, data in [
            (0, fixture.read_bytes()), (1, evidence), (3, evidence), (0, partial.read_bytes()),
            (0, evidence.replace(b"identify", b"survey")), (0, evidence + b"(3) hs0 18DAF110#035902FF\n"),
        ]:
            with ask_board("identify") as peer:
                reply_board(peer, data, flags)
                wait_board("closed")
        with ask_board("identify") as peer:
            # Oversized length alone must close the grant before reading a body.
            peer.sendall(bytes([0]) + (65537).to_bytes(4, 'big'))
            wait_board("closed")
        print("VIN search grant, release and rejection of unrelated or incomplete logs passed")

    # USB inventory start
    with launch_board_helper("--usb") as proc:
        initialize_board()
        access = json.loads(call("coverage"))["request_access"]
        assert access["app_configured"] and access["usb_review_configured"]
        assert not access["raw_commands"] and not access["ecu_writes"]
        assert not access["adapter_check"]["vehicle_evidence"]
        actions = access["request_session"]
        assert actions["vehicle_unplugged"] == ["board", "adapter_check"]
        assert actions["parked_vehicle"] == ["listen_29"]
        assert access["listen_29"]["result"] == "app_session.reception"
        assert not access["listen_29"]["diagnostic_requests"]
        assert not access["listen_29"]["electrical_silence_verified"]
        rejected("request_session", action="listen_29")
        assert actions["session"] == ["current", "release"]
        assert sorted(actions["isolated_bench"]) == sorted(
            "identify vin29 survey inspection address media freeze freeze29 calibration obd29 readiness29 fault29 cal29 telemetry telemetry29 timeline heater body parking parts archive".split())
        for key in ["serial", "confirmed", "command", "transport", "execute", "binding", "registry_id"]:
            rejected("request_session", action="listen_29", **{key: True})
            rejected("request_session", action="adapter_check", **{key: True})
            rejected("request_session", action="board", **{key: True})
        wait_board("idle")
        good = bytes([0, 1, 0, 0, 5, 1, 1, 1, 16, 0, 1, 1, 8, 0])
        with ask_board("current") as peer:
            reply_board(peer, fixture.read_bytes(), 0)
            wait_board("ready", capture=True)
            assert json.loads(call("diagnose_session"))["packet_count"] > 0
            rejected("request_session", action="board")
            release_board()

        rejected("request_session", action="board")
        rejected("collect_usb", wait_seconds=91)
        rejected("collect_usb", wait_seconds=0, arm=True)
        rejected("collect_usb", wait_seconds=90, watch_id="missing")
        rejected("collect_usb", wait_seconds=90, arm=True, watch_id="missing")
        rejected("request_session", action="board")
        wait_board("idle")
        for action in ["current", "survey", "identify", "vin29", "inspection", "address", "media", "freeze", "freeze29", "calibration", "obd29", "readiness29", "fault29", "cal29",
                       "telemetry", "telemetry29", "timeline", "heater", "parking", "body"]:
            with ask_board(action) as peer:
                reply_board(peer, good)
                wait_board("closed")
        print("Packaged helper rejects board requests before valid USB evidence")

    # The positive path requires a USB device. Use a separate test-only
    # Cargo target which replaces enumeration and no other server behavior.
    subprocess.run([sys.executable, "tests/build_usb_peer.py"], check=True)
    usb_peer = "out/usb_peer"
    (Path(home) / "rr-test-usb-peer").touch()
    with launch_board_helper("--usb", executable=usb_peer) as proc:
        initialize_board()
        rejected("request_session", action="board")
        def arm_usb():
            armed = json.loads(call("collect_usb", wait_seconds=90, arm=True))
            assert set(armed) == {"watch_id", "state", "active_commands", "vehicle_verified", "window_seconds", "next"}
            assert armed["state"] == "armed" and armed["window_seconds"] == 90
            assert not armed["active_commands"] and not armed["vehicle_verified"]
            assert len(armed["watch_id"]) == 32 and len(bytes.fromhex(armed["watch_id"])) == 16
            return armed["watch_id"]

        first = arm_usb()
        rejected("request_session", action="board")
        second = arm_usb()
        assert second != first
        rejected("collect_usb", wait_seconds=90, watch_id=first)
        rejected("collect_usb", wait_seconds=90, watch_id=second)
        armed = arm_usb()
        release_board()
        rejected("collect_usb", wait_seconds=90, watch_id=armed)
        armed = arm_usb()
        rejected("collect_usb", wait_seconds=89, watch_id=armed)
        rejected("collect_usb", wait_seconds=90, watch_id=armed)
        armed = arm_usb()
        call("collect_usb", wait_seconds=0)
        rejected("collect_usb", wait_seconds=90, watch_id=armed)
        armed = arm_usb()
        done = json.loads(call("collect_usb", wait_seconds=90, watch_id=armed))
        assert done["prepared"] and done["synthetic"]
        rejected("collect_usb", wait_seconds=90, watch_id=armed)
        rejected("request_session", action="board")
        call("collect_usb", wait_seconds=90)
        arm_usb()
        rejected("request_session", action="board")
        release_board()
        print("USB preparation, single use, expiry bounds and invalidation passed")

        # Race release against a real stdio request with a delayed test inventory.
        counter += 1
        delayed = counter
        print(json.dumps(dict(jsonrpc="2.0", id=delayed, method="tools/call",
            params=dict(name="collect_usb", arguments=dict(wait_seconds=4)))),
            file=proc.stdin, flush=True)
        deadline = time.monotonic() + 3
        while not (Path(home) / "watch-started").exists():
            assert time.monotonic() < deadline
            time.sleep(.01)
        release_board()
        deadline = time.monotonic() + 3
        while not (Path(home) / "watch-cancelled").exists():
            assert time.monotonic() < deadline
            time.sleep(.01)
        (Path(home) / "finish-watch").touch()
        late = json.loads(proc.stdout.readline())
        assert late["id"] == delayed and ("error" in late or late["result"].get("isError"))
        assert "superseded" in str(late)
        rejected("request_session", action="board")
        wait_board("idle")
        print("Release invalidates late USB results")
        for seconds in (0, 1, 2, 3, 91):
            call("collect_usb", wait_seconds=90)
            if seconds == 91:
                rejected("collect_usb", wait_seconds=seconds)
            else:
                call("collect_usb", wait_seconds=seconds)
            rejected("request_session", action="board")
            wait_board("idle")
        call("collect_usb", wait_seconds=90)
        release_board()
        rejected("request_session", action="board")
        wait_board("idle")
        with ask_board() as peer:
            rejected("request_session", action="current")
            assert "No operator-selected log" in call("diagnose_session")
            reply_board(peer, good)
            status = wait_board("ready")
            assert status["action"] == "board" and "synthetic" not in status
            board = status["board"]
            assert board["usb_id"] == "18E1:0104" and board["device_release"] == "0100"
            assert board["result"] == "reply_received" and board["transport"] == "direct_usb"
            assert (board["kind"], board["status"], board["firmware"]) == (5, 1, "1.1.16.0")
            assert board["bootloader"] == "1.1.8.0"
            assert board["reference_match"] and not board["vehicle_verified"]
            assert "No operator-selected log" in call("diagnose_session")
            assert "No operator-selected log" in call("read_events", offset=0)
            rejected("inspect_packets", offset=0)
        wait_board("closed")  # Mac revoked access after sharing.
        rejected("request_session", action="board")  # Single-use observation.
        with ask_board():
            pass  # Mac declined.
        wait_board("closed")

        for flags, data in [
            (0, fixture.read_bytes()), (1, good), (2, good), (3, good), (5, good),
            (4, good[:1] + b"\x01\x01" + good[3:]), (4, good[:10]), (4, good[:-1]), (4, good + b"x"), (4, b"\x02" + good[1:]),
            (4, good[:3] + b"\x05" + bytes(10)), (4, good[:3] + b"\x02" + good[4:]),
        ]:
            with ask_board() as peer:
                reply_board(peer, data, flags)
                wait_board("closed")
        for code, result in enumerate(["review_invalid", "transport_error", "invalid_reply",
                                       "cleanup_uncertain"], 1):
            with ask_board() as peer:
                reply_board(peer, bytes([1, 1, 0, code]) + bytes(10))
                report = wait_board("ready")["board"]
                assert report["result"] == result and report["transport"] == "usb_serial"
                assert not any(key in report for key in ("bootloader", "firmware", "kind", "status"))
                release_board()
                assert peer.recv(1) == b""
        rejected("request_session", action="adapter_check")
        rejected("request_session", action="adapter_check", serial=True)
        setup_ok = bytes([1]) + good[1:]
        for flags, result in [(4, setup_ok), (5, good), (5, setup_ok[:-1]),
                              (5, setup_ok[:5] + bytes([2]) + setup_ok[6:]), (0, fixture.read_bytes())]:
            with ask_board("adapter_check") as peer:
                reply_board(peer, result, flags)
                wait_board("closed")
        for stage, outcome in enumerate(("startup_failed", "pin8_failed", "hs_setup_failed", "ms_setup_failed"), 5):
            with ask_board("adapter_check") as peer:
                reply_board(peer, bytes([1, 1, 0, stage]) + bytes(10), 5)
                data = wait_board("ready")["board"]
                assert data["result"] == outcome and not data["vehicle_verified"]
                assert data["pin8_setup_acknowledged"] == (stage >= 7)
                assert data["hs_setup_acknowledged"] == (stage == 8)
                assert not data["ms_setup_acknowledged"] and "firmware" not in data
                release_board()
        with ask_board("adapter_check") as peer:
            reply_board(peer, setup_ok, 5)
            status = wait_board("ready")
            assert status["action"] == "adapter_check"
            data = status["board"]
            assert data["result"] == "setup_acknowledged" and data["pin8_setup_acknowledged"]
            assert data["hs_setup_acknowledged"] and data["ms_setup_acknowledged"]
            assert not data["electrical_silence_verified"]
            assert not data["can_reception_verified"] and not data["electrical_routing_verified"] and not data["vehicle_verified"]
            assert "No operator-selected log" in call("diagnose_session")
            release_board()
        rejected("request_session", action="adapter_check")
        print("Board approval, typed relay replies, revocation and capture isolation passed")

        # Synthetic transport and socket fixtures only. The real app validates
        # the bound adapter revision and owns the private recording.
        rejected("request_session", action="listen_29")
        call("collect_usb", wait_seconds=3)  # Test peer changes before recheck.
        rejected("request_session", action="listen_29")
        counts = bytes.fromhex("0140 0003 0000 0000")
        for flags, result in [(0, fixture.read_bytes()), (4, good), (5, setup_ok),
                              (6, counts[:-1]), (6, counts + b"x"), (6, bytes.fromhex("0001 0002 0000 0000")),
                              (6, bytes.fromhex("0000 0000 0001 0000")), (6, bytes.fromhex("C350 0001 0001 0001"))]:
            with ask_board("listen_29") as peer:
                reply_board(peer, result, flags)
                wait_board("closed")
        with ask_board("listen_29") as peer:
            rejected("request_session", action="current")
            reply_board(peer, counts, 6)
            status = wait_board("ready")
            assert set(status) == {"code", "action", "state", "reception"}
            assert status["action"] == "listen_29"
            assert status["reception"] == {
                "hs":{"frames":320, "distinct_ids":3}, "ms":{"frames":0, "distinct_ids":0},
                "seconds_per_bus":2, "id_bits":29, "electrical_silence_verified":False,
                "ecu_diagnosis":False,
            }
            assert "No operator-selected log" in call("diagnose_session")
            rejected("inspect_packets", offset=0)
            release_board()
            assert peer.recv(1) == b""
        rejected("request_session", action="listen_29")
        print("Count-only CAN grants, malformed results, capture isolation and release passed")
# Board end
