"""Run only on the dedicated release account. Limit total build RSS on Darwin."""
from pathlib import Path
import os
import signal
import subprocess
import time

number = int(os.environ["GITHUB_RUN_NUMBER"])
version = f"0.3.{number}"
for name, prefix in [("Cargo.toml", 'version = "'), ("Cargo.lock", 'name = "rrdiagnostics"\nversion = "')]:
    path = Path(name)
    text = path.read_text()
    old = prefix + '0.3.0"'
    if old not in text:
        raise ValueError(f"Unexpected version in {name}")
    path.write_text(text.replace(old, prefix + version + '"', 1))

for key, value in [("CFBundleShortVersionString", version), ("CFBundleVersion", str(number+2))]:
    subprocess.run(["plutil", "-replace", key, "-string", value, "Mac/Info.plist"], check=True)

for command in [
    ["cargo", "test", "--locked", "--test", "reader"],
    ["cargo", "test", "--locked", "--lib", "mongoose::"],
    ["cargo", "test", "--locked", "--lib", "wire::tests"],
    ["cargo", "test", "--locked", "--lib", "wire::measurement::"],
    ["cargo", "test", "--locked", "--lib", "capture::calibration::"],
    ["cargo", "test", "--locked", "--lib", "capture::module_read::"],
    ["cargo", "test", "--locked", "--lib", "capture::display::tests::"],
    ["cargo", "test", "--locked", "--lib", "--", "capture::exchanges::", "capture::timeline::"],
    ["cargo", "test", "--locked", "--features", "mcp", "--bin", "rr-mcp", "network::tests::"],
    ["cargo", "test", "--locked", "--lib", "--", "suspension::", "capture::events::"],
    ["cargo", "test", "--locked", "--lib", "capture::readiness::"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::telemetry_tests::", "--", "--ignored"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::obd29_tests::readiness29_serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::cal29::"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::cal29_tests::serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::cal29_tests::vin29_serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::fault29::"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::fault29_tests::serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::obd29_tests::telemetry29_serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::obd29_tests::scale29_serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::obd29_tests::serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "wire::tests::calibration_tests::serial_stream", "--", "--ignored", "--exact"],
    ["cargo", "test", "--locked", "--lib", "capture::ds2_result::"],
    ["cargo", "test", "--locked", "--lib", "capture::heater_"],
    ["cargo", "test", "--locked", "--lib", "--features", "mcp", "bridge::"],
    ["cargo", "test", "--locked", "--lib", "sdd::"],
    ["cargo", "test", "--locked", "--lib", "configuration::"],
    ["./build.sh"], ["./check-ui.sh"], ["./verify.sh"],
    ["/usr/bin/python3", "tests/mcp.py"], ["./bench/test.sh"],
]:
    print("Running", *command, flush=True)
    job = subprocess.Popen(command, start_new_session=True)
    while job.poll() is None:
        rss = subprocess.check_output(["/bin/ps", "-U", "rr-ci", "-o", "rss="], text=True)
        if sum(map(int, rss.split())) > 4 * 1024 * 1024:
            os.killpg(job.pid, signal.SIGKILL)
            job.wait()
            raise MemoryError("4 GiB runner limit reached")
        time.sleep(1)
    if job.returncode:
        raise SystemExit(job.returncode)

Path("out/version").write_text(version)
