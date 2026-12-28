# Fell for Range Rover L322

Native macOS capture reader, USB inspector and diagnostic simulator. GPL-3.0-only. The default profile is a 2008 3.6 TDV8. Select a different year and engine from the sidebar.

**No vehicle connection is implemented in this release.** There is no validated JLR USB transport, live ECU scan or vehicle write path. All six module cards, telemetry, clearing, service, configuration, compressor and offset controls are synthetic. Do not use any simulated value as a maintenance specification.

## Install

On Apple Silicon with macOS 14 or newer, expand Fell-arm64.zip and drag Fell.app into Applications. This build has an ad hoc signature and no Apple notarization. Gatekeeper may block downloaded copies. Building from reviewed source is an option. No background service, kernel extension or Windows runtime is needed.

## Use

- **Modules** shows six example systems. Enter a VIN to preview a profile. Confirming a profile change starts a fresh simulation and discards the previous simulation and recording. A manufacturer code links to the reference index. Save report exports model state and the action history.
- **Telemetry** graphs a rolling sample window. Record starts appending all five simulated channels with UTC timestamps. Stop pauses recording. CSV saves the accumulated rows. Save before quitting. The limit is 100,000 samples.
- **Workshop** models corner offsets, a timed compressor, courtesy lighting and a service counter. Cancel leaves state unchanged. Actions require a confirmation in Swift and an affirmative flag in Rust.
- **Capture reader** opens response-only logs. Load example uses synthetic data. Export decoded log preserves interpreted responses with timestamps and source IDs. Keep the original file for evidence. Only a subset of services is parsed. The graph uses sample order and autoscaling.
- **Code index** searches by prefix. Coverage depends on the selected engine. Chart identifiers do not establish fault definitions or ECU availability.
- **USB devices** lists connected USB products. Scan before and after attaching the cable, enter its VID:PID and read endpoint descriptors. Save output separately after each step. Inventory can include other devices. Review files for personal data before sharing. Binary comparison takes one endpoint's concatenated payload bytes, never a complete USB PCAP.

See [technical notes and evidence](TECHNICAL.md) for VIN coverage, file formats, protocol assumptions, sources and validation gaps.

## Build and verification

On an Apple Silicon Mac with Xcode, a recent stable Rust toolchain supporting edition 2024, and Cargo on PATH, from the repository root run

```sh
./build.sh
cargo test --locked --test reader
./check-ui.sh
./verify.sh
./bench/test.sh
```

The build produces out/Fell.app and out/Fell-arm64.zip. Cargo.lock pins dependencies. The generator links the debug library for metadata and the app links the release library. The UI test exercises Swift and Rust together in AppKit hosting views at 960 and 1380 points. The package check extracts the ZIP, verifies its signature and architecture and runs the packaged executable offscreen against its bundled fixture. Rendered PNGs remain in out. These checks do not automate clicking on a logged-in desktop.

The separate bench exercise builds a reference **GM II** driver for arm64 and runs its Python pseudo-terminal tests. It is never linked into Fell. Keep real equipment unplugged for this test. The vendor-specific C implementation and harness are Apache-2.0, with their own LICENSE and NOTICE. Changes to the reference port lock are documented in TECHNICAL.md.
