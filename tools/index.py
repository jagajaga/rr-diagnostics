"""Build a reference of LM petrol chart identifiers. Never imports repair text."""
import re
import subprocess
from pathlib import Path


def fetch(url):
    return subprocess.check_output(["curl", "--max-time", "25", "-fsSL", url], text=True)


index = []
for year in range(2003, 2013):
    catalogue = fetch(f"https://charm.li/Land%20Rover/{year}/")
    for path in re.findall(r'href="([^"]*Range%20Rover%20%28LM[^"]*)"', catalogue):
        engine = "4.4 V8 BMW" if "M62" in path else "4.4 V8 AJ"
        if "4.2L" in path:
            engine = "4.2 V8 SC"
        elif "5.0L" in path:
            engine = "5.0 V8 SC" if "SC" in path else "5.0 V8"
        url = "https://charm.li" + path + "Repair%20and%20Diagnosis/A%20L%20L%20%20Diagnostic%20Trouble%20Codes%20%28%20DTC%20%29/"
        page = fetch(url)
        codes = sorted(set(a + ("-" + b if b else "") for a, b in
                           re.findall(r">([PCBU][0-3][0-9A-F]{3})(?:-?([0-9A-F]{2}))?<", page)))
        print(year, engine, len(codes), flush=True)
        if codes:
            index.append(f"{year}|{engine}|{url}|" + " ".join(codes))
Path("data/lm.txt").write_text("\n".join(index)+"\n")
