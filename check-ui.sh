#!/bin/bash
set -eu
swiftc -parse-as-library -target arm64-apple-macos14.0 -I out out/Bindings.swift Mac/{Panel,Session}.swift tests/Render.swift target/release/librrdiagnostics.a -framework IOKit -framework CoreFoundation -o out/render
out/render
