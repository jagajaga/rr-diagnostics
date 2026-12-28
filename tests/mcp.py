"""Exercise the actual packaged stdio executable without a network or vehicle."""
import json
import os
import subprocess
import sys
from pathlib import Path

helper = sys.argv[1] if len(sys.argv)>1 else 'out/RRDiagnostics.app/Contents/Helpers/rr-mcp'
fixture = Path('tests/sample.log')
index = os.getenv('RR_SDD_TEST_INDEX')
args = [helper, '--capture', str(fixture)] + (['--sdd', index] if index else [])
proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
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
    assert 'error' in row or row.get('result', {}).get('isError'), row


try:
    intro = rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
    assert 'tools' in intro['result']['capabilities']
    rpc('notifications/initialized',{},True)
    tools = rpc('tools/list',{})['result']['tools']
    print([x['name'] for x in tools])
    assert len(tools)==12 and all(x['annotations']['readOnlyHint'] for x in tools)
    assert json.loads(call('coverage'))['operator_capture']
    assert json.loads(call('coverage'))['sdd169'] == bool(index)
    assert 'sdd_candidates' not in json.loads(call('diagnose_session'))
    assert json.loads(call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B-22'))['sdd_total'] == int(bool(index))
    if index:
        hit = json.loads(call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B-22'))['sdd_matches'][0]
        assert hit['module']=='PCM' and len(hit['possible_causes'])==5
        assert json.loads(call('lookup_code',year=2008,engine='4.2 V8 SC',prefix='P132B-22'))['sdd_total']==0
        data = bytes.fromhex('62f190') + b'SALLMAM738A123456'
        frames = [b'\x10\x14'+data[:6], b'\x21'+data[6:13], b'\x22'+data[13:], bytes.fromhex('075902AF132B2209')]
        sample = ''.join(f'({i}) can0 7E8#{f.hex()}\n' for i,f in enumerate(frames))
        result = json.loads(call('analyze_capture',log=sample))
        assert result['sdd_candidates'][0]['candidates']==[hit]
        assert 'sdd_candidates' not in json.loads(call('analyze_capture',log=sample+fixture.read_text()))
        print('Private SDD lookup, VIN selection and ambiguity checks passed')
    assert json.loads(call('identify_vehicle',vin='SALLMAM738A123456'))['candidate']['year']==2008
    assert 'control performance' in call('lookup_code',year=2008,engine='3.6 TDV8',prefix='P132B')
    assert json.loads(call('diagnose_session'))['responder_count']==3
    assert json.loads(call('diagnose_session'))['obd_last_reported_counts']=={'can0 7E8':{'stored':1}}
    assert 'C1A20' in call('read_events',offset=0)
    assert 'P0401' in call('analyze_capture',log=fixture.read_text())
    assert 'P0401' in call('compare_scans',before=fixture.read_text(),after='(1) can0 7E8#024300')
    assert json.loads(call('inspect_packets',source='can0 7E8',offset=0))['total']==5
    field=dict(source='can0 7E8',prefix='410C',start_bit=16,bits=16,little_endian=False,signed=False,scale=0.25,bias=0)
    assert json.loads(call('extract_field',field=field,offset=0))['time_and_value'][0][1]==800
    d = json.loads(call('compare_series',reference=[100,160],observed=[100,130]))
    assert d['signed_peak']==-30 and d['mean_absolute_error']==15
    off='(1) can0 234#00\n'*3
    on='(1) can0 234#80\n'*3
    assert json.loads(call('compare_states',off_1=off,on_1=on,off_2=off,on_2=on))['candidates'][0]['bit_lsb0']==7
    assert json.loads(call('simulate_change',action='pump'))['simulation_only']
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
    with subprocess.Popen([helper, '--raw', os.environ['RR_2010_CSV']], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        rpc('initialize',dict(protocolVersion='2025-11-25',capabilities={},clientInfo=dict(name='rr-check',version='1')))
        rpc('notifications/initialized',{},True)
        sample = json.loads(call('diagnose_session'))
        assert sample['sequence_gaps']==45 and sample['source_count']==68
        assert sample['packet_count']==51695 and sample['fault_count']==sample['responder_count']==0
        assert json.loads(call('inspect_packets',source="csv0 0000073B",offset=380))['total']==382
        assert "sequence discontinuity" in call('read_events',offset=0)
        print("2010 L322 raw capture passed")
