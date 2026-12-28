#!/bin/bash
set -eu
dest=$(mktemp -d)
ditto -x -k out/RRDiagnostics-arm64.zip "$dest"
app="$dest/RRDiagnostics.app"
codesign --verify --strict "$app"
lipo -verify_arch arm64 "$app/Contents/MacOS/RRDiagnostics"
RR_DIAGNOSTICS_SCREENSHOTS="$PWD/out" "$app/Contents/MacOS/RRDiagnostics" --verify-package
shasum -a 256 out/RRDiagnostics-arm64.zip
rm -r "$dest"
