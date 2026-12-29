"""Run from the repository root with python3 -I tests/extract_records.py."""
import base64
import contextlib
import hashlib
import importlib.util
import io
import os
from pathlib import Path
import stat
import struct
import tempfile
import unittest
from unittest import mock
import uuid
import warnings

from cryptography.hazmat.primitives.ciphers.aead import AESGCM


spec = importlib.util.spec_from_file_location("extractor", "tools/extract_records.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)
FIXTURES = Path("tests/fixtures")
PASSWORD = "synthetic-cafe\u0301-archive"
ARCHIVE = base64.b64decode((FIXTURES / "rrarchive.b64").read_bytes().strip(), validate=True)


def seal(plain):
    header = b"RRARCH01" + os.urandom(16)
    nonce = os.urandom(12)
    secret = "synthetic-caf\u00e9-archive".encode()
    key = hashlib.pbkdf2_hmac("sha256", secret, header[8:], 600_000, 32)
    return header + nonce + AESGCM(key).encrypt(nonce, plain, header)


class Extraction(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.path = self.root / "source.rrarchive"
        self.path.write_bytes(ARCHIVE)
        self.out = self.root / "output"
        self.out.mkdir()

    def check_files(self, expected):
        folder, hashes = tool.extract(self.path, self.out, PASSWORD)
        self.assertEqual(folder.parent, self.out)
        self.assertEqual(stat.S_IMODE(folder.stat().st_mode), 0o700)
        self.assertEqual({f.name for f in folder.iterdir()}, set(expected))
        self.assertEqual(hashes, {name: hashlib.sha256(data).hexdigest()
                                  for name, data in expected.items()})
        for name, data in expected.items():
            member = folder / name
            self.assertEqual(stat.S_IMODE(member.stat().st_mode), 0o600)
            self.assertEqual(member.read_bytes(), data)
        return folder

    def test_pair_and_duplicates(self):
        originals = {"Summary.xml": (FIXTURES / "ccf.xml").read_bytes(),
                     "Responses.log": (FIXTURES / "vin29.log").read_bytes()}
        first = self.check_files(originals)
        self.assertNotEqual(first, self.check_files(originals))
        with mock.patch.object(tool.uuid, "uuid4", return_value=uuid.UUID(first.name[3:])):
            with self.assertRaises(FileExistsError):
                tool.extract(self.path, self.out, PASSWORD)
        self.assertEqual((first / "Summary.xml").read_bytes(), originals["Summary.xml"])
        self.assertEqual(len(list(self.out.iterdir())), 2)

    def test_single_files(self):
        raw = b"(1.0) hs0 123#FEED\r\n"
        for name, flag, length, data in [
            ("CAN.log", 1, 0, raw),
            ("Responses.log", 0, 0, raw),
            ("Summary.xml", 0, 5, b"\xff\xfe\n\x00\x00"),
        ]:
            self.path.write_bytes(seal(struct.pack(">BQI", flag, 0, length) + data))
            self.check_files({name: data})

    def test_bad_password_damage_and_lengths(self):
        with self.assertRaises(ValueError):
            tool.extract(self.path, self.out, PASSWORD + "!")
        for data in [b"", ARCHIVE[:65], ARCHIVE[:-1], ARCHIVE + b"\0",
                     b"x" + ARCHIVE[1:], ARCHIVE[:32] + bytes([ARCHIVE[32] ^ 1]) + ARCHIVE[33:],
                     ARCHIVE[:-1] + bytes([ARCHIVE[-1] ^ 1]),
                     seal(struct.pack(">BQI", 1, 0, 0)),
                     seal(struct.pack(">BQI", 0, 0, 2) + b"x"),
                     seal(struct.pack(">BQI", 1, 0, 1) + b"xy"),
                     seal(struct.pack(">BQI", 2, 0, 0) + b"z"),
                     seal(struct.pack(">BQI", 0, 253402300800, 0) + b"z"),
                     seal(struct.pack(">BQI", 0, 0, 0) + bytes(tool.MAX_MEMBER + 1))]:
            self.path.write_bytes(data)
            with self.assertRaises(ValueError):
                tool.extract(self.path, self.out, PASSWORD)
            self.assertEqual(list(self.out.iterdir()), [])

    def test_links_fifo_and_size(self):
        file_link = self.root / "link"
        file_link.symlink_to(self.path)
        folder_link = self.root / "linked"
        folder_link.symlink_to(self.out)
        fifo = self.root / "fifo"
        os.mkfifo(fifo)
        large = self.root / "large"
        with large.open("wb") as file:
            file.truncate(tool.MAX_ARCHIVE + 1)
        for source, folder in [(file_link, self.out), (self.path, folder_link),
                               (fifo, self.out), (large, self.out)]:
            with self.assertRaises((ValueError, OSError)):
                tool.extract(source, folder, PASSWORD)
            self.assertEqual(list(self.out.iterdir()), [])

    def test_failed_write(self):
        with mock.patch.object(tool.os, "fsync", side_effect=[None, OSError("disk full")]):
            with self.assertRaises(OSError):
                tool.extract(self.path, self.out, PASSWORD)
        self.assertEqual(list(self.out.iterdir()), [])

    def test_cli_no_echo_fallback(self):
        def blocked(_):
            warnings.warn("password may be echoed", tool.getpass.GetPassWarning)
            self.fail("continued after echo warning")

        with mock.patch.object(tool.sys, "argv", ["extract_records", str(self.path), str(self.out)]), \
                contextlib.redirect_stderr(io.StringIO()) as errors, \
                contextlib.redirect_stdout(io.StringIO()) as output:
            with mock.patch.object(tool.getpass, "getpass", side_effect=blocked):
                self.assertEqual(tool.main(), 1)
            self.assertEqual(list(self.out.iterdir()), [])
            with mock.patch.object(tool.getpass, "getpass", return_value=PASSWORD):
                self.assertEqual(tool.main(), 0)
            self.assertIn("unencrypted", errors.getvalue())
            self.assertIn(hashlib.sha256((FIXTURES / "ccf.xml").read_bytes()).hexdigest(), output.getvalue())
            self.assertNotIn(PASSWORD, output.getvalue() + errors.getvalue())


if __name__ == "__main__":
    unittest.main()
