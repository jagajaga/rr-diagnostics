#!/bin/bash
set -eu
dest=$(mktemp -d)
ditto -x -k out/Fell-arm64.zip "$dest"
app="$dest/Fell.app"
codesign --verify --strict "$app"
lipo -verify_arch arm64 "$app/Contents/MacOS/Fell"
FELL_SCREENSHOTS="$PWD/out" "$app/Contents/MacOS/Fell" --verify-package
shasum -a 256 out/Fell-arm64.zip
rm -r "$dest"
