Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Connector power check** now rejects readings below 9,000 mV or at or above 36,264 mV. Previous builds accepted any nonzero indication. These [adapter limits](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#connector-power-indication) cannot establish that the voltage is safe. Check bench power independently.

**OBD freeze frames** show saved engine conditions in Fault codes, Systems, Session and the diagnostic report. The app keeps stored readings separate from live measurements. Try the [synthetic recording](https://github.com/jagajaga/rr-diagnostics/blob/main/tests/fixtures/obd-freeze.log) through Session → Open responses.

**Isolated bench only.** The new [frame 00 read](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#obd-freeze-frames) checks the trigger before and after the readings. [MCP clients](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-an-obd-freeze-frame) can request this operation. Starting it and sharing the fresh result require separate approvals. USB and virtual serial tests used software peers.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
