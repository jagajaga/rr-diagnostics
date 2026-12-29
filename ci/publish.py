"""Publish a draft only after all uploads match their expected hashes."""
import hashlib
import json
import os
from pathlib import Path
import urllib.error
import urllib.request

repo = "jagajaga/rr-diagnostics"
api = f"https://api.github.com/repos/{repo}"
version = Path("out/version").read_text().strip()
tag = "v" + version
sha = os.environ["GITHUB_SHA"]


def request(endpoint, data=None, method=None):
    if not endpoint.startswith((api + "/", f"https://uploads.github.com/repos/{repo}/")):
        raise ValueError("Unexpected GitHub endpoint")
    binary = isinstance(data, bytes)
    payload = data if binary or data is None else json.dumps(data).encode()
    headers = {"Authorization": "Bearer " + os.environ["GH_TOKEN"],
               "Content-Type": "application/octet-stream" if binary else "application/json",
               "Accept": "application/vnd.github+json"}
    if binary and data.startswith(b"<?xml"):
        headers["Content-Type"] = "application/xml"
    req = urllib.request.Request(endpoint, data=payload, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=90) as response:
        return json.loads(response.read() or b"null")


# A rerun of an older commit must never replace a newer release.
if request(api + "/commits/main")["sha"] != sha:
    print("Superseded by another push")
    raise SystemExit(0)

archive = Path("out/RRDiagnostics-arm64.zip")
checksum = archive.with_suffix(".sha256")
checksum.write_text(hashlib.sha256(archive.read_bytes()).hexdigest() + "  " + archive.name + "\n")
for item in request(api + "/releases?per_page=100"):
    if item["tag_name"] == tag:
        if item["target_commitish"] != sha:
            raise RuntimeError("Tag already in use for a different commit")
        if not item["draft"]:
            print(item["html_url"])
            raise SystemExit(0)
        request(item["url"], method="DELETE")

release = request(api + "/releases", {
    "tag_name": tag, "target_commitish": sha, "draft": True,
    "name": "RR Diagnostics " + version,
    "body": Path("ci/notes.md").read_text() + "\n\nSource commit " + sha,
})
for path in [archive, checksum, Path("out/appcast.xml")]:
    data = path.read_bytes()
    target = release["upload_url"].split("{")[0] + "?name=" + path.name
    asset = request(target, data)
    if asset.get("digest") != "sha256:" + hashlib.sha256(data).hexdigest():
        raise RuntimeError("Upload verification failed")
if request(api + "/commits/main")["sha"] != sha:
    request(release["url"], method="DELETE")
    raise SystemExit(0)
result = request(release["url"], {"draft": False, "make_latest": "true"}, "PATCH")
print(result["html_url"])

# Use GitHub timestamps for both ends so local clock skew cannot affect delivery time.
# Releases can already be public if the optional metrics API is unavailable.
try:
    from datetime import datetime
    def timestamp(value):
        return datetime.fromisoformat(value.replace("Z", "+00:00"))

    event = request(api + "/actions/runs/" + os.environ["GITHUB_RUN_ID"])
    elapsed = timestamp(result["published_at"]) - timestamp(event["created_at"])
    message = (f"{tag} was public {elapsed.total_seconds():.0f}s after GitHub created the "
               "push workflow, including queue time, signing and publication.")
    print(message)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(message, file=summary)
except (OSError, KeyError, ValueError, AttributeError) as error:
    print(f"::warning::Could not measure public release time ({type(error).__name__})")
