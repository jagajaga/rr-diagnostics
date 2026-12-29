#!/bin/bash
set -eu
export MACOSX_DEPLOYMENT_TARGET=14.0
./ci/sparkle.sh
./bridge.sh
cargo build --release --locked -j 3 --lib
cargo build --release --locked -j 3 --features mcp --bin rr-mcp
app=out/RRDiagnostics.app/Contents
mkdir -p "$app/MacOS" "$app/Resources"
mkdir -p "$app/Frameworks"
rm -rf "$app/Frameworks/Sparkle.framework"
ditto out/Sparkle.framework "$app/Frameworks/Sparkle.framework"
cp out/Sparkle-LICENSE "$app/Resources/"
cp Mac/Info.plist "$app/"
rm -f "$app/Resources/sample.log"
cp LICENSE "$app/Resources/"
swift tools/Icon.swift
iconutil -c icns out/RRDiagnostics.iconset -o "$app/Resources/RRDiagnostics.icns"
swiftc -j 3 -parse-as-library -O -target arm64-apple-macos14.0 -I out -F out -framework Sparkle -Xlinker -rpath -Xlinker @executable_path/../Frameworks out/Bindings.swift Mac/*.swift target/release/librrdiagnostics.a -framework IOKit -framework CoreFoundation -o "$app/MacOS/RRDiagnostics"
mkdir -p "$app/Helpers"
cp target/release/rr-mcp "$app/Helpers/"
codesign --force -s - "$app/Helpers/rr-mcp"
codesign --force -s - out/RRDiagnostics.app
codesign --verify --strict out/RRDiagnostics.app
ditto -c -k --keepParent out/RRDiagnostics.app out/RRDiagnostics-arm64.zip
