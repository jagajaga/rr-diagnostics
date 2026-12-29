"""Generate the interoperability fixture from public synthetic data only."""
import base64
import hashlib
import pathlib
import secrets
import struct
import unicodedata

from cryptography.hazmat.primitives.ciphers.aead import AESGCM

if __name__ == "__main__":
    fixtures = pathlib.Path("tests/fixtures")
    xml = (fixtures / "ccf.xml").read_bytes()
    log = (fixtures / "vin29.log").read_bytes()
    salt = secrets.token_bytes(16)
    nonce = secrets.token_bytes(12)
    header = b"RRARCH01" + salt
    plain = struct.pack(">BQI", 0, 1700000000, len(xml)) + xml + log
    password = unicodedata.normalize("NFC", "synthetic-cafe\u0301-archive").encode()
    key = hashlib.pbkdf2_hmac("sha256", password, salt, 600000, 32)
    blob = header + nonce + AESGCM(key).encrypt(nonce, plain, header)
    print(base64.b64encode(blob).decode("ascii"))
