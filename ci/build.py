"""Release checks on the dedicated Mac. Only overlap jobs with separate outputs."""
import os
from pathlib import Path
import signal
import subprocess
import time

# These tests each create a fresh PTY pair. Preserve the real response windows.
SERIAL = [
    "telemetry_tests::serial_stream", "telemetry_tests::scale11_serial_stream",
    "obd29_tests::readiness29_serial_stream", "cal29_tests::serial_stream",
    "cal29_tests::vin29_serial_stream", "fault29_tests::serial_stream",
    "obd29_tests::telemetry29_serial_stream", "obd29_tests::scale29_serial_stream",
    "obd29_tests::serial_stream", "calibration_tests::serial_stream",
]
FILTERS = [
    "mongoose::", "wire::tests", "wire::measurement::", "capture::calibration::",
    "capture::module_read::", "capture::dashboard::", "capture::display::tests::", "capture::exchanges::",
    "capture::timeline::", "suspension::", "capture::events::", "capture::readiness::",
    "wire::cal29::", "wire::fault29::", "capture::ds2_result::", "capture::heater_",
    "sdd::", "configuration::",
]
TEST = ["cargo", "test", "--locked"]
JOBS = {
    # Cargo serializes writes to the debug target. Tests run after releasing the lock.
    "serial": ([], TEST + ["--lib", "--", "--ignored", "--exact", "--test-threads=10"]
               + ["wire::tests::" + name for name in SERIAL]),
    "engine": ([], TEST + ["--lib", "--"] + FILTERS),
    "reader": ([], TEST + ["--test", "reader"]),
    "network": (["reader"], TEST + ["--features", "mcp", "--bin", "rr-mcp", "network::tests::"]),
    "bridge": (["network"], TEST + ["--lib", "--features", "mcp", "bridge::"]),
    "bench": ([], ["./bench/test.sh"]),
    "app": ([], ["./build.sh"]),
    "package": (["app"], ["./verify.sh"]),
    "harness": (["app"], ["./check-ui.sh", "--compile-only"]),
    "sessions": (["harness"], ["out/render", "--checks"]),
    "960": (["harness"], ["out/render", "--width-960"]),
    "1380": (["harness"], ["out/render", "--width-1380"]),
    # mcp.py relinks the test USB peer used by sessions.
    "mcp": (["sessions"], ["/usr/bin/python3", "tests/mcp.py"]),
}


def run(jobs):
    start = time.monotonic()
    active, times = {}, {}
    peak = 0
    try:
        while len(times) < len(jobs):
            for name, (dependencies, command) in jobs.items():
                if name in times or name in active or not all(d in times for d in dependencies):
                    continue
                print("Running", name, *command, flush=True)
                active[name] = (time.monotonic(), subprocess.Popen(command, start_new_session=True))
            if not active:
                raise RuntimeError("Unreachable release check")
            rss = subprocess.check_output(["/bin/ps", "-U", "rr-ci", "-o", "rss="], text=True)
            peak = max(peak, sum(map(int, rss.split())))
            if peak > 4 * 1024 * 1024:
                raise MemoryError("4 GiB runner limit reached")
            for name, (began, job) in list(active.items()):
                if job.poll() is None:
                    continue
                if job.returncode:
                    raise RuntimeError(f"{name} exited with {job.returncode}")
                del active[name]
                times[name] = time.monotonic() - began
                print(f"Passed {name} in {times[name]:.2f}s", flush=True)
            if active:
                time.sleep(0.25)
    finally:
        for _, job in active.values():
            try:
                os.killpg(job.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            job.wait()
    return times, time.monotonic() - start, peak


def main():
    number = int(os.environ["GITHUB_RUN_NUMBER"])
    version = f"0.3.{number}"
    os.environ["RR_RELEASE_VERSION"] = version
    os.environ["RR_PACKAGE_WORKERS"] = "4"
    for key, value in [("CFBundleShortVersionString", version), ("CFBundleVersion", str(number+2))]:
        subprocess.run(["plutil", "-replace", key, "-string", value, "Mac/Info.plist"], check=True)
    times, elapsed, peak = run(JOBS)
    for width in (960, 1380):
        for index in range(38):
            if not Path(f"out/{width}-{index}.png").stat().st_size:
                raise RuntimeError(f"Empty screenshot {width}-{index}")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(f"Build and checks took {elapsed:.1f}s. Peak sampled RSS was {peak/1024:.0f} MiB. "
              "Parallel times overlap.\n\n| Check | Seconds |\n|---|---:|", file=summary)
        for name, seconds in times.items():
            print(f"| {name} | {seconds:.1f} |", file=summary)
    print(f"Build and checks {elapsed:.1f}s, peak RSS {peak/1024:.0f} MiB")
    Path("out/version").write_text(version)


if __name__ == "__main__":
    main()
