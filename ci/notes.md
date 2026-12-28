Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Systems, Fault codes and Telemetry** work from session data. Inspect recorded sources, filter codes, review UDS status flags and export a report or channel CSV. The app starts empty. The simulator screens, example recording and MCP simulation tool have been removed from the package.

**OBD recording** checks the supported PID mask per source and polls up to six standard measurements for up to 36 reads. It requires operator confirmation and an isolated test bus. No cable or vehicle has been verified.

**Claude-Persist for Mac** is available in AI connection. Enable optional USB identification during setup and use Copy USB request for a 90-second cable check. Leave the vehicle end disconnected. The helper can inspect numeric USB details while RR Diagnostics is closed. Disable that permission through setup.

**Ask in app** lets a local client request an unsaved session or propose a bench scan. Match the code and review each request. Starting a scan and sharing its results require separate confirmation. The report now shows missing CAN evidence and year-specific DS2 and MOST limits.

**Scan both CAN buses** is an experimental isolated-bench operation. It checks up to 20 candidate addresses for 2007–09 and 16 for 2010–12. A matching VIN, year and engine are required before each fault request. Stop after a request to keep partial results. See [the address evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#two-bus-survey).

The session view and MCP reports separate unknown results, negative responses and explicit zero counts by source. Try the [synthetic recording](https://github.com/jagajaga/rr-diagnostics/blob/main/tests/survey.log) in Open responses. MCP now has 16 tools. The release contains no installer or extracted JLR library.

Direct USB and macOS USB serial, both CAN routes, VIN discovery and fault reads remain experimental. Tests used replay, a virtual serial port and offline data. No physical adapter or L322 validation, full module scan, ECU writes or tuning. [Isolated bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
