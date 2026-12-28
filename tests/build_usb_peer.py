"""Build only the hardware-free MCP peer for tests. Never ship this executable."""
import json
import subprocess
from pathlib import Path

build = subprocess.check_output([
    "cargo", "test", "--locked", "--features", "mcp", "--test", "usb_peer",
    "--no-run", "--message-format=json"], text=True)
peer, = [r["executable"] for r in map(json.loads, build.splitlines())
         if r.get("executable") and r["target"]["name"] == "usb_peer"]
target = Path("out/usb_peer")
target.parent.mkdir(exist_ok=True)
if target.is_symlink():
    target.unlink()
target.symlink_to(peer)
