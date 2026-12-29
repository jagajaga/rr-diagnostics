"""Installed separately by the builder administrator. Never run checkout code as the signer."""
import base64
import ctypes
import json
import os
from pathlib import Path
import plistlib
import pwd
import re
import shutil
import stat
import subprocess
import tempfile
import time
import urllib.request
from xml.etree import ElementTree as ET

ROOT = Path("/Library/RRDiagnostics/Signing")
KEY = Path.home() / ".rr-signing/rr.ed25519"
SIGN = ROOT / "spark/bin/sign_update"
REPO = "jagajaga/rr-diagnostics"
BUNDLE = "io.github.jagajaga.rrdiagnostics"
ZIP = "RRDiagnostics-arm64.zip"
NS = "http://www.andymatuschak.org/xml-namespaces/sparkle"
TEAM = "P7VZX463FJ"
IDENTITY = "7311832B4D5AF8369EEAB031F2AC2AD296C16AF6"
FILES = ["MacOS/RRDiagnostics", "Helpers/rr-mcp", "Resources/RRDiagnostics.icns"]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def run(*args, timeout=120):
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            stdin=subprocess.DEVNULL, timeout=timeout)
    if result.returncode:
        # Never log keychain contents, tool arguments or notarization credentials.
        message = result.stderr.decode(errors="replace").strip().splitlines()
        raise RuntimeError(f"{Path(args[0]).name} failed: " + (message[-1][:240] if message else str(result.returncode)))
    return result.stdout


def credentials():
    # The existing builder configuration supplies only paths and a profile name.
    output = run("/bin/bash", "-c", '''
        set -eu
        source "$HOME/.rr-signing/apple.env"
        printf '%s\\n' "$SIGNING_KEYCHAIN" "$SIGNING_KEYCHAIN_PASSWORD_FILE" "$NOTARY_PROFILE"
    ''')
    chain, unlock, profile = output.decode().splitlines()
    # Use the Security API so the unlock value is never in the process list.
    security = ctypes.CDLL("/System/Library/Frameworks/Security.framework/Security")
    ref = ctypes.c_void_p()
    require(security.SecKeychainOpen(os.fsencode(chain), ctypes.byref(ref)) == 0, "Cannot open signing keychain")
    secret = Path(unlock).read_bytes().rstrip(b"\n")
    require(security.SecKeychainUnlock(ref, len(secret), secret, True) == 0, "Cannot unlock signing keychain")
    require(IDENTITY.encode() in run("security", "find-identity", "-v", "-p", "codesigning", chain),
            "Developer ID identity unavailable")
    return chain, profile


def feed(archive, version, build):
    signature = run(SIGN, "-f", KEY, "-p", archive).decode().strip()
    require(len(base64.b64decode(signature, validate=True)) == 64, "Bad signature length")
    run(SIGN, "-f", KEY, "--verify", archive, signature)
    ET.register_namespace("sparkle", NS)
    rss = ET.Element("rss", version="2.0")
    channel = ET.SubElement(rss, "channel")
    ET.SubElement(channel, "title").text = "RR Diagnostics"
    ET.SubElement(channel, f"{{{NS}}}bundleIdentifier").text = BUNDLE
    item = ET.SubElement(channel, "item")
    ET.SubElement(item, "title").text = f"RR Diagnostics {version}"
    ET.SubElement(item, f"{{{NS}}}version").text = build
    ET.SubElement(item, f"{{{NS}}}shortVersionString").text = version
    ET.SubElement(item, f"{{{NS}}}minimumSystemVersion").text = "14.0"
    url = f"https://github.com/{REPO}/releases/download/v{version}/{ZIP}"
    ET.SubElement(item, "enclosure", {f"{{{NS}}}edSignature": signature},
                  url=url, type="application/octet-stream", length=str(archive.stat().st_size))
    path = archive.with_name("appcast.xml")
    ET.ElementTree(rss).write(path, encoding="utf-8", xml_declaration=True)
    run(SIGN, "-f", KEY, path)
    run(SIGN, "-f", KEY, "--verify", path)
    return path


def package(work, number, parts):
    version, build = f"0.3.{number}", str(number + 2)
    chain, profile = credentials()
    app = work / "RRDiagnostics.app"
    contents = app / "Contents"
    for name in FILES:
        target = contents / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(base64.b64decode(parts[name], validate=True))
        if name.startswith("Resources/"):
            require(target.read_bytes()[:4] == b"icns", "Invalid icon")
        else:
            require(run("lipo", "-archs", target).strip() == b"arm64", "Expected an arm64 executable")
            target.chmod(0o755)
    info = plistlib.loads((ROOT / "Info.plist").read_bytes())
    require(info["CFBundleIdentifier"] == BUNDLE, "Wrong application template")
    info.update(CFBundleShortVersionString=version, CFBundleVersion=build)
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    shutil.copyfile(ROOT / "LICENSE", contents / "Resources/LICENSE")
    shutil.copyfile(ROOT / "spark/LICENSE", contents / "Resources/Sparkle-LICENSE")
    framework = contents / "Frameworks/Sparkle.framework"
    framework.parent.mkdir()
    run("ditto", ROOT / "spark/Sparkle.framework", framework)
    base = framework / "Versions/B"
    # Sign nested bundles first, never recursively sign caller-supplied content.
    for target in [base / "XPCServices/Downloader.xpc", base / "XPCServices/Installer.xpc",
                   base / "Autoupdate", base / "Updater.app", framework, contents / FILES[1], app]:
        run("codesign", "--force", "--options", "runtime", "--timestamp",
            "--keychain", chain, "--sign", IDENTITY, target)
    run("codesign", "--verify", "--deep", "--strict", app)
    archive = work / ZIP
    run("ditto", "-c", "-k", "--keepParent", app, archive)
    submission = json.loads(run("xcrun", "notarytool", "submit", archive, "--keychain-profile",
                                profile, "--keychain", chain, "--output-format", "json",
                                "--wait", "--timeout", "12m", timeout=800))
    require(submission.get("status") == "Accepted", "Notarization did not succeed " + str(submission.get("id")))
    print("Apple accepted", version, submission.get("id"), flush=True)
    run("xcrun", "stapler", "staple", app)
    run("xcrun", "stapler", "validate", app)
    run("codesign", "--verify", "--deep", "--strict", "-R", f'=anchor apple generic and certificate leaf[subject.OU] = "{TEAM}"', app)
    archive.unlink()
    run("ditto", "-c", "-k", "--keepParent", app, archive)
    return archive, feed(archive, version, build)


def verify_run(request):
    run_id = request["run"]
    require(type(run_id) is int and run_id > 0, "Invalid run")
    url = f"https://api.github.com/repos/{REPO}/actions/runs/{run_id}"
    with urllib.request.urlopen(url, timeout=20) as response:
        job = json.load(response)
    require(job["status"] == "in_progress" and job["event"] == "push" and
            job["path"] == ".github/workflows/release.yml" and job["head_branch"] == "main" and
            job["head_repository"]["full_name"] == REPO and job["head_sha"] == request["sha"]
            and job["run_number"] == request["number"], "Expected an active main release")
    return job["run_number"]


def consume():
    source = ROOT / "inbox/request"
    if not source.exists():
        return
    with os.fdopen(os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        props = os.fstat(stream.fileno())
        require(stat.S_ISREG(props.st_mode) and props.st_uid == pwd.getpwnam("rr-ci").pw_uid
                and props.st_nlink == 1 and props.st_size <= 100_000_000, "Invalid request file")
        source.unlink()
        request = json.loads(stream.read(100_000_001))
    nonce = request["nonce"]
    require(isinstance(nonce, str) and re.fullmatch("[0-9a-f]{32}", nonce), "Invalid release id")
    out = ROOT / "outbox"
    for old in out.iterdir():
        if re.fullmatch("[0-9a-f]{32}", old.name) and old.stat().st_mtime < time.time() - 86400:
            old.unlink()
    result = {"error": "Signing failed. Check the builder signing log."}
    try:
        number = verify_run(request)
        with tempfile.TemporaryDirectory() as tmp:
            archive, xml = package(Path(tmp), number, request["parts"])
            result = {file.name: base64.b64encode(file.read_bytes()).decode() for file in (archive, xml)}
    finally:
        with tempfile.NamedTemporaryFile(dir=out, delete=False, mode="w") as reply:
            json.dump(result, reply)
        os.chmod(reply.name, 0o644)
        os.replace(reply.name, out / nonce)


if __name__ == "__main__":
    os.umask(0o077)
    consume()
