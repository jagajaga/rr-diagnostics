"""Optional UDS cross-check on a synthetic fixture. Requires udsoncan 1.26.1."""
from pathlib import Path
from udsoncan import Response
from udsoncan.services import ReadDTCInformation as DTC

lines = Path(__file__).with_name("fixtures").joinpath("extended.log").read_text().splitlines()
frames = [bytes.fromhex(line.split("#")[1]) for line in lines[1:]]
assert len(frames) == 8 and frames[3] == frames[7] == bytes.fromhex("07 59 02 AF 13 2B 22 09")
opening = DTC.interpret_response(Response.from_payload(frames[3][1:]), subfunction=2)
fault, = opening.service_data.dtcs
assert DTC.make_request(6, dtc=fault.id, extended_data_record_number=0xff).get_payload() == bytes.fromhex("19 06 13 2B 22 FF")
assert frames[4][:2] == bytes.fromhex("10 10") and [f[0] for f in frames[5:7]] == [0x21, 0x22]
reply = frames[4][2:] + frames[5][1:] + frames[6][1:]
assert len(reply) == 16 and reply[:2] == bytes.fromhex("59 06")
# One-byte values are a fixture assumption. This does not verify a JLR layout.
result = DTC.interpret_response(Response.from_payload(reply), subfunction=6,
                                extended_data_size=1, tolerate_zero_padding=False)
stored, = result.service_data.dtcs
assert fault.id == stored.id == 0x132B22
assert fault.status.get_byte_as_int() == stored.status.get_byte_as_int() == 9
assert [(r.record_number, r.raw_data[0]) for r in stored.extended_data] == [
    (1, 12), (2, 11), (3, 200), (4, 2), (16, 128)
]
print("Independent UDS decoder agrees on request, DTC, status and five synthetic records")
