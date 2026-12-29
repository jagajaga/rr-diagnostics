"""Extract a private RRARCH01 archive on macOS or Linux with Python 3.10+ and cryptography.

This offline fallback checks the envelope, password and file sizes. It leaves
the original bytes uninterpreted, including any XML and diagnostic records.
"""
import argparse
from contextlib import suppress
import getpass
import hashlib
import os
from pathlib import Path
import stat
import struct
import sys
import unicodedata
import uuid
import warnings

from cryptography.exceptions import InvalidTag
from cryptography.hazmat.primitives.ciphers.aead import AESGCM


MAX_MEMBER = 8 * 1024 * 1024
MAX_ARCHIVE = 17 * 1024 * 1024
READ_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC


def _read(path: Path) -> bytes:
    with os.fdopen(os.open(path, READ_FLAGS), "rb") as f:
        before = os.fstat(f.fileno())
        if not stat.S_ISREG(before.st_mode) or not 65 < before.st_size <= MAX_ARCHIVE:
            raise ValueError("Choose a complete regular archive file up to 17 MiB.")
        data = f.read(before.st_size + 1)
        after = os.fstat(f.fileno())
        if (len(data) != before.st_size or after.st_size != before.st_size
                or before.st_mtime_ns != after.st_mtime_ns):
            raise ValueError("Archive changed during the read.")
        return data


def _records(data: bytes, password: str) -> dict[str, bytes]:
    if not data.startswith(b"RRARCH01"):
        raise ValueError("Unrecognized archive version.")
    normalized = unicodedata.normalize("NFC", password)
    secret = normalized.encode("utf-8")
    if len(normalized.strip()) < 12 or len(secret) > 1024:
        raise ValueError("Check the archive password.")
    key = hashlib.pbkdf2_hmac("sha256", secret, data[8:24], 600_000, 32)
    try:
        plain = AESGCM(key).decrypt(data[24:36], data[36:], data[:24])
    except InvalidTag:
        raise ValueError("Authentication failed. Check the password and archive.") from None

    raw, created, size = struct.unpack_from(">BQI", plain)
    log_size = len(plain) - 13 - size
    if (created >= 253402300800 or raw not in (0, 1)
            or not 0 <= log_size <= MAX_MEMBER or size > MAX_MEMBER
            or (raw and size) or not (size or log_size)):
        raise ValueError("Invalid archive layout.")
    records = {}
    if size:
        records["Summary.xml"] = plain[13:13 + size]
    if log_size:
        records["CAN.log" if raw else "Responses.log"] = plain[13 + size:]
    return records


def _private(info: os.stat_result, mode: int) -> None:
    if info.st_uid != os.geteuid() or stat.S_IMODE(info.st_mode) != mode:
        raise PermissionError("Choose a private local folder with POSIX permissions.")


def _same(folder: int, name: str, original: os.stat_result) -> bool:
    current = os.stat(name, dir_fd=folder, follow_symlinks=False)
    return os.path.samestat(current, original)


def extract(archive: Path, destination: Path, password: str) -> tuple[Path, dict[str, str]]:
    """Extract to a newly created folder and return its path and verified digests."""
    records = _records(_read(archive), password)
    name = "RR-" + str(uuid.uuid4()).upper()
    parent = os.open(destination, READ_FLAGS | os.O_DIRECTORY)
    try:
        os.mkdir(name, 0o700, dir_fd=parent)
        folder = os.open(name, READ_FLAGS | os.O_DIRECTORY, dir_fd=parent)
        info = None
        created = {}
        digests = {}
        try:
            info = os.fstat(folder)
            _private(info, 0o700)
            for filename, original in records.items():
                flags = os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC
                with os.fdopen(os.open(filename, flags, 0o600, dir_fd=folder), "w+b") as f:
                    created[filename] = os.fstat(f.fileno())
                    _private(created[filename], 0o600)
                    f.write(original)
                    f.flush()
                    os.fsync(f.fileno())
                    f.seek(0)
                    copy = f.read(len(original) + 1)
                    if copy != original or not _same(folder, filename, created[filename]):
                        raise OSError("Extracted record failed verification.")
                    digests[filename] = hashlib.sha256(copy).hexdigest()
            if not _same(parent, name, info):
                raise OSError("Extraction folder changed.")
        except BaseException:
            # Remove only our own original directory entries on failure.
            for member, attributes in created.items():
                with suppress(FileNotFoundError):
                    if _same(folder, member, attributes):
                        os.unlink(member, dir_fd=folder)
            with suppress(FileNotFoundError):
                if info is not None and _same(parent, name, info):
                    os.rmdir(name, dir_fd=parent)
            raise
        finally:
            os.close(folder)
    finally:
        os.close(parent)
    return destination / name, digests


def main() -> int:
    parser = argparse.ArgumentParser(description="Extract unencrypted RR Diagnostics records offline.")
    parser.add_argument("archive", type=Path)
    parser.add_argument("destination", type=Path, help="existing private local directory")
    args = parser.parse_args()
    print("Extracted files are unencrypted and may contain a full VIN. Use a private local folder.",
          file=sys.stderr)
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("error", getpass.GetPassWarning)
            password = getpass.getpass("Archive password: ")
        directory, digests = extract(args.archive, args.destination, password)
    except (getpass.GetPassWarning, EOFError):
        print("Use an interactive terminal with password echo disabled.", file=sys.stderr)
        return 1
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1
    print("Extracted to", directory)
    for filename, digest in digests.items():
        print(digest, filename, sep="  ")
    return 0


if __name__ == "__main__":
    sys.exit(main())
