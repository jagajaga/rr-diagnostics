# RR Diagnostics for Range Rover L322

Native macOS capture reader, USB inspector, MCP server and diagnostic simulator. GPL-3.0-only. The app starts with an empty session. The default reference and simulation profile is a 2008 3.6 TDV8. Select a different year and engine from the sidebar.

**No vehicle connection is implemented in this release.** There is no validated JLR USB transport, live ECU scan or vehicle write path. All six module cards, telemetry, clearing, service, configuration, compressor and offset controls are synthetic. Do not use any simulated value as a maintenance specification.

[Download the Apple Silicon build](https://github.com/jagajaga/rr-diagnostics/releases/latest) · [Connect an AI client](MCP.md) · [System coverage and sources](COVERAGE.md)

![RR Diagnostics showing a synthetic capture](docs/session.png)

## Install

On Apple Silicon with macOS 14 or newer, expand RRDiagnostics-arm64.zip and drag RRDiagnostics.app into Applications. This build has an ad hoc signature and no Apple notarization. Gatekeeper may block downloaded copies. Building from reviewed source is an option. No background service, kernel extension or Windows runtime is needed.

## Investigate a capture

1. Open a diagnostic response log or unfiltered classic CAN capture in **Session**. The app builds its source list from the file. The bundled example is synthetic.
2. Select any source. **Signal explorer** shows timestamps, bytes and available interpretations. Unknown payloads remain accessible.
3. To test a field, enter an optional hex prefix, zero-based starting bit, width from 1 to 32, signedness, byte order, scale and offset. Start counts from the beginning of the payload including the prefix. Big endian counts from the most significant bit and little endian from the least. The plot displays up to 3,000 recent points. CSV exports the full selected series.
4. **AI connection** sets up Codex, Cursor, Claude Desktop or VS Code. Other clients can use the manual configuration. Share only logs you intend the client to read. See [the tool reference](MCP.md).

![Signal explorer showing synthetic responses](docs/explorer.png)

## Simulation and reference

- **Modules** shows six example systems. Enter a VIN to preview a profile. Confirming a profile change starts a fresh simulation and discards the previous simulation and recording. A manufacturer code links to the reference index. Save report exports model state and the action history.
- **Telemetry** graphs a rolling sample window. Record starts appending all five simulated channels with UTC timestamps. Stop pauses recording. CSV saves the accumulated rows. Save before quitting. The limit is 100,000 samples.
- **Workshop** models corner offsets, a timed compressor, courtesy lighting and a service counter. Cancel leaves state unchanged. Actions require a confirmation in Swift and an affirmative flag in Rust.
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
/usr/bin/python3 tests/mcp.py
./bench/test.sh
```

The build produces out/RRDiagnostics.app and out/RRDiagnostics-arm64.zip. Cargo.lock pins dependencies. The generator links the debug library for metadata and the app links the release library. The UI test exercises Swift and Rust together in AppKit hosting views at 960 and 1380 points. The package check extracts the ZIP, verifies its signature and architecture and runs the packaged executable offscreen against its bundled fixture. Rendered PNGs remain in out. These checks do not automate clicking on a logged-in desktop.

The separate bench exercise builds a reference **GM II** driver for arm64 and runs its Python pseudo-terminal tests. It is never linked into RR Diagnostics. Keep real equipment unplugged for this test. The vendor-specific C implementation and harness are Apache-2.0, with their own LICENSE and NOTICE. Changes to the reference port lock are documented in TECHNICAL.md.

## Automatic releases

[Release runs](https://github.com/jagajaga/rr-diagnostics/actions/workflows/release.yml) start on pushes to main. A dedicated Apple Silicon runner builds and checks the package, exercises the MCP protocol, verifies the archive and publishes the ZIP and SHA-256 checksum. A superseded build is skipped. Release versions are 0.3 followed by the workflow run number. Failed runs never promote a draft.

The runner uses a dedicated non-admin account, a 4 GiB RSS budget and a pre-job guard installed outside the checkout. The release workflow never accepts pull requests. Maintain the guard separately when changing repository, branch or workflow names. Keep the runner restricted to trusted release code.
