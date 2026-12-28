#!/bin/bash
set -eu
export MACOSX_DEPLOYMENT_TARGET=14.0
mkdir -p out
cargo build --locked -j 3 --features generator --bin bindings
cargo build --locked -j 3 --lib
target/debug/bindings generate --library target/debug/librrdiagnostics.a --language swift --out-dir out --no-format
cp out/rrdiagnosticsFFI.modulemap out/module.modulemap
mv out/rrdiagnostics.swift out/Bindings.swift
