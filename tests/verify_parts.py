"""Optional independent check of the synthetic parts capture with udsoncan 1.26.1."""
from pathlib import Path
from udsoncan import Response
from udsoncan.services import ReadDataByIdentifier as Read

for did in [0xF190, 0xF111, 0xF191, 0xF112, 0xF113, 0xF188, 0xF124]:
    assert Read.make_request([did],didconfig=None).get_payload() == bytes([0x22, 0xF1, did & 255])

lines = Path(__file__).with_name("fixtures").joinpath("parts.log").read_text().splitlines()
frames = [bytes.fromhex(line.split("#")[1]) for line in lines]
expected = [
    (0xF190, b"SALLMAM738A123456"),
    (0xF111, b"TEST-100-AA"),
    (0xF113, b"TEST-200-AB"),
    (0xF188, b"TEST-300-AC"),
    (0xF124, b"TEST-400-AD"),
]
assert len(frames) == len(expected) * 3
for i, (did, value) in enumerate(expected):
    first, second, last = frames[3*i:3*i+3]
    assert [first[0], second[0], last[0]] == [0x10, 0x21, 0x22]
    payload = first[2:] + second[1:] + last[1:]
    assert len(payload) == first[1]
    result = Read.interpret_response(Response.from_payload(payload), [did],
                                     didconfig={did: f"{len(value)}s"},
                                     tolerate_zero_padding=False)
    assert result.service_data.values == {did: (value,)}
print("Seven UDS read shapes, synthetic VIN and four part values agree")
