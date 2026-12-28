Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Restart RR Diagnostics and your AI client after updating.** This release adds two [single-module MCP requests](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-one-module) for parts or faults and snapshots. Choose the module on the Mac from a saved scan. Review the VIN and operation before reading. Approve sharing separately.

- **OBD-II** adds intake air temperature polling. The [29-bit read](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/obd29.md) follows advertised support masks through 40, distinguishes gauge and absolute rail pressure and checks the masks again. Previously saved logs may omit newly required readings. They remain readable as individual responses.
- **CAN** groups matching full U-codes across response addresses in MCP, with separate timestamps, status and availability.
- **I-bus** adds [offline comparisons](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#compare-timed-i-bus-recordings) of independently observed times and labels. It cannot set the clock or write to the display.
- **[2008 TDV8 research](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/2008%20TDV8%20network%20diagnostics.md)** covers seven photographed EOBD readings, the 2007–09 clock and CAN fault evidence.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
