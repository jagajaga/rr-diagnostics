#!/bin/bash
set -eu
export MACOSX_DEPLOYMENT_TARGET=14.0
./bridge.sh
cargo build --release --locked -j 3 --lib
app=out/Fell.app/Contents
mkdir -p "$app/MacOS" "$app/Resources"
cp Mac/Info.plist "$app/"
cp LICENSE tests/sample.log "$app/Resources/"
swift tools/Icon.swift
iconutil -c icns out/Fell.iconset -o "$app/Resources/Fell.icns"
swiftc -parse-as-library -O -target arm64-apple-macos14.0 -I out out/Bindings.swift Mac/*.swift target/release/libfell.a -framework IOKit -framework CoreFoundation -o "$app/MacOS/Fell"
codesign --force -s - out/Fell.app
codesign --verify --strict out/Fell.app
ditto -c -k --keepParent out/Fell.app out/Fell-arm64.zip
