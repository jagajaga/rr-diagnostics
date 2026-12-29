Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Configuration comparisons** now distinguish ECU and file sources. The app rejects mismatched or unknown active source types and flags possible reuse of a saved diagnostic session. See [what the session can establish](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/configuration.md#check-what-was-read). These checks use synthetic summaries. Vehicle writes and recovery remain unavailable.

**Manufacturer switch states** appear alongside numeric values in telemetry, stored fault readings, reports, CSV and MCP when the shared or local SDD library gives one matching label. Choose **Single** in Telemetry to see when each change was first observed. Checked with synthetic recordings. Physical ECU support remains unverified.

**11-bit OBD telemetry** checks pressure and airflow scales per responder within 37 requests. A failed scale check withholds both values from the saved analysis. Verified with synthetic replies and Mac virtual serial ports.

**Check the Mac connection before plugging in.** Restart RR Diagnostics and your AI client after installing. Enable **Allow until quit** in **AI connection**. The copied USB request now calls [check_connection](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#check-the-open-app-before-inserting-the-cable) to confirm the running helper reaches a matching app version. This check does not touch USB, open a review or read vehicle data.

For a first cable check, wait for the chat to confirm that the Mac has [saved its starting USB list](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#prepare-a-usb-watch). Then plug in the USB end only. The two calls share one 90-second window. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
