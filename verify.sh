#!/bin/bash
set -eu
dest=$(mktemp -d)
ditto -x -k out/RRDiagnostics-arm64.zip "$dest"
app="$dest/RRDiagnostics.app"
codesign --verify --strict "$app"
lipo -verify_arch arm64 "$app/Contents/MacOS/RRDiagnostics"
RR_DIAGNOSTICS_SCREENSHOTS="$PWD/out" "$app/Contents/MacOS/RRDiagnostics" --verify-package
for screen in Systems "Fault codes"; do
  RR_SCREEN="$screen" RR_SURVEY_FIXTURE="$PWD/tests/survey.log" "$app/Contents/MacOS/RRDiagnostics" --verify-package
done
for operation in pin8 parking; do
  RR_SCREEN="USB devices" RR_OPERATION="$operation" "$app/Contents/MacOS/RRDiagnostics" --verify-package
done
RR_TELEMETRY_FIXTURE="$PWD/tests/sample.log" "$app/Contents/MacOS/RRDiagnostics" --verify-package
shasum -a 256 out/RRDiagnostics-arm64.zip
rm -r "$dest"
