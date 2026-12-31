#!/bin/bash
set -eu
/usr/bin/python3 tests/build_usb_peer.py
swiftc -j 3 -parse-as-library -target arm64-apple-macos14.0 -I out out/Bindings.swift Mac/{Panel,Session,Automatic,Connector,Measurements,Diagnostics,Configuration,Snapshots,RecordArchive,RecordFiles,Archives}.swift tests/{Connection,Render,RecordFileTests,ArchiveTests}.swift target/release/librrdiagnostics.a -framework IOKit -framework CoreFoundation -o out/render
if [[ ${1:-} != --compile-only ]]; then out/render; fi
