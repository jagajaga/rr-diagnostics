Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Scan both CAN buses** is an experimental isolated-bench operation. It checks up to 20 candidate addresses for 2007–09 and 16 for 2010–12. A matching VIN, year and engine are required before each fault request. Stop after a request to keep partial results. See [the address evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#two-bus-survey).

The session view and MCP reports separate unknown results, negative responses and explicit zero counts by source. Try the [synthetic recording](https://github.com/jagajaga/rr-diagnostics/blob/main/tests/survey.log) in Open responses. MCP retains 15 read-only tools. The release contains no installer or extracted JLR library.

Direct USB and macOS USB serial, both CAN routes, VIN discovery and fault reads remain experimental. Tests used replay, a virtual serial port and offline data. No physical adapter or L322 validation, full module scan, ECU writes or tuning. [Isolated bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
