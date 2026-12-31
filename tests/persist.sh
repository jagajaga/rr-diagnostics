#!/bin/bash
# Optional. Run from the project root after ./build.sh with a JDK and Claude Persist for Mac.
set -eu
: "${JAVA_HOME:?Point JAVA_HOME at a JDK 17 home}"
: "${PERSIST_JARS:?Set PERSIST_JARS to the desktop app Contents/app directory}"
helper=${RR_HELPER:-"$PWD/out/RRDiagnostics.app/Contents/Helpers/rr-mcp"}
classes=$(mktemp -d)
trap 'rm -r "$classes"' EXIT
"$JAVA_HOME/bin/javac" -proc:none -cp "$PERSIST_JARS/*" -d "$classes" tests/Persist.java
swiftc -parse-as-library -target arm64-apple-macos14.0 -I out out/Bindings.swift \
    Mac/{Panel,Session,Automatic,Connector,Measurements,Diagnostics,Configuration,Snapshots,RecordArchive,RecordFiles,Archives}.swift tests/Persist.swift \
    target/release/librrdiagnostics.a -framework IOKit -framework CoreFoundation -o "$classes/test"
"$classes/test" "$helper" "$JAVA_HOME/bin/java" "$classes:$PERSIST_JARS/*"
