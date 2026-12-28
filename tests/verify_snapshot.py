"""Optional independent UDS check on the synthetic fixture. Requires udsoncan 1.26.1."""
from pathlib import Path
from udsoncan import Response
from udsoncan.services import ReadDTCInformation as DTC

# Same service bytes as the software peer checks after ISO-TP framing.
assert DTC.make_request(2, status_mask=0xAF).get_payload() == bytes.fromhex("19 02 AF")
assert DTC.make_request(3).get_payload() == bytes.fromhex("19 03")
assert DTC.make_request(4, dtc=0x132B22, snapshot_record_number=1).get_payload() == bytes.fromhex("19 04 13 2B 22 01")

lines = Path(__file__).with_name("fixtures").joinpath("snapshot.log").read_text().splitlines()
frames = [bytes.fromhex(line.split("#")[1]) for line in lines]
assert frames[5][:2] == bytes.fromhex("10 10")
assert [f[0] for f in frames[6:]] == [0x21, 0x22]
record = frames[5][2:] + frames[6][1:] + frames[7][1:]
assert len(record) == 16


def decode(data):
    response = Response.from_payload(data)
    result = DTC.interpret_response(response, subfunction=data[1],
                                    tolerate_zero_padding=False,
                                    dtc_snapshot_did_size=2,
                                    didconfig={0x0504: ">H", 0x0505: ">H"})
    fault, = result.service_data.dtcs
    assert fault.id == 0x132B22
    return fault


assert decode(frames[3][1:]).status.get_byte_as_int() == 9
assert decode(frames[4][1:]).snapshots == [1]
stored = decode(record)
assert stored.status.get_byte_as_int() == 9
assert [(s.record_number, s.did, s.data) for s in stored.snapshots] == [
    (1, 0x0504, (100,)), (1, 0x0505, (200,))]
print("Independent UDS request, snapshot index, DTC, status and two raw values agree")

# A second snapshot can belong to a different DTC with the same base code.
archive = Path(__file__).with_name("fixtures").joinpath("archive.log").read_text().splitlines()
frames = [bytes.fromhex(line.split("#")[1]) for line in archive]
assert frames[3:6] == [frames[13],frames[11],frames[12]]
assert decode(frames[3][1:]).status.get_byte_as_int() == 9
first_index = frames[4][2:] + frames[5][1:]
listing = DTC.interpret_response(Response.from_payload(first_index), subfunction=3,
                                 tolerate_zero_padding=False).service_data.dtcs
assert [(f.id, f.snapshots) for f in listing] == [(0x132B22, [1]), (0x132B23, [2])]
assert frames[6][2:] + frames[7][1:] + frames[8][1:] == record
assert DTC.make_request(4, dtc=listing[1].id, snapshot_record_number=2).get_payload() == bytes.fromhex("19 04 13 2B 23 02")
other = DTC.interpret_response(Response.from_payload(frames[9][2:] + frames[10][1:]),
                               subfunction=4, tolerate_zero_padding=False,
                               dtc_snapshot_did_size=2, didconfig={0x0504: ">H"})
second, = other.service_data.dtcs
assert second.id == 0x132B23 and second.status.get_byte_as_int() == 8
assert [(s.record_number, s.did, s.data) for s in second.snapshots] == [(2, 0x0504, (120,))]
print("Independent UDS decoder agrees on both archive keys, statuses, readings and rechecks")
