"""The runner sends three files and receives the stapled, signed bundle and appcast."""
import base64
import json
import os
from pathlib import Path
import secrets
import tempfile
import time
from sign_release import FILES, ROOT, ZIP

nonce = secrets.token_hex(16)
app = Path("out/RRDiagnostics.app/Contents")
data = {
    "run": int(os.environ["GITHUB_RUN_ID"]), "number": int(os.environ["GITHUB_RUN_NUMBER"]),
    "sha": os.environ["GITHUB_SHA"], "nonce": nonce,
    "parts": {name: base64.b64encode((app / name).read_bytes()).decode() for name in FILES},
}
with tempfile.NamedTemporaryFile(dir=ROOT / "inbox", delete=False, mode="w") as stream:
    json.dump(data, stream)
os.chmod(stream.name, 0o644)
os.replace(stream.name, ROOT / "inbox/request")
reply = ROOT / "outbox" / nonce
for _ in range(450):
    if reply.exists():
        result = json.loads(reply.read_bytes())
        if "error" in result:
            raise RuntimeError(result["error"])
        for name in [ZIP, "appcast.xml"]:
            (Path("out") / name).write_bytes(base64.b64decode(result[name], validate=True))
        break
    time.sleep(2)
else:
    raise TimeoutError("No signing response. Release withheld.")
