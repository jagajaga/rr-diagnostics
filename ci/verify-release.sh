#!/bin/bash
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
zip=out/RRDiagnostics-arm64.zip
feed=out/appcast.xml
ditto -x -k "$zip" "$tmp"
app="$tmp/RRDiagnostics.app"
test "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$(cat out/version)"
test "$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")" = "$((GITHUB_RUN_NUMBER + 2))"
codesign --verify --deep --strict "$app"
for component in "$app" "$app/Contents/Helpers/rr-mcp" "$app/Contents/Frameworks/Sparkle.framework"; do
  codesign --verify --strict -R '=anchor apple generic and certificate leaf[subject.OU] = "P7VZX463FJ" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists' "$component"
  codesign -dv --verbose=4 "$component" 2>&1 | grep 'flags=.*runtime' >/dev/null
done
xcrun stapler validate "$app"
spctl --assess --type execute --verbose=2 "$app"
swiftc ci/verify-update.swift -o "$tmp/verify-update"
"$tmp/verify-update" "$app" "$zip" "$feed"
# Negative controls exercise both trust checks without launching altered code.
cp "$feed" "$tmp/bad.xml"
sed -i '' 's/RR Diagnostics/XX Diagnostics/g' "$tmp/bad.xml"
if "$tmp/verify-update" "$app" "$zip" "$tmp/bad.xml"; then exit 1; fi
cp "$zip" "$tmp/bad.zip"
printf 'XX' | dd of="$tmp/bad.zip" conv=notrunc 2>/dev/null
if "$tmp/verify-update" "$app" "$tmp/bad.zip" "$feed"; then exit 1; fi
"$app/Contents/MacOS/RRDiagnostics" --verify-package
