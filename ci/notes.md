Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Code index** now finds local hexadecimal codes regardless of how you type the prefix or letters. The fix applies to the app and MCP. Existing SDD indexes continue to work.

**Cluster diagnostics** adds a disconnected pin 8 setup check and an isolated parking-aid bench experiment. The read requires an independent reference, matching module identification and explicit confirmation. The pin 8 path has passed software peer checks only. Keep the vehicle disconnected.

**I-bus analysis** accepts passive recordings and synchronized pin 8 observations. Systems and MCP show timing and candidate evidence. The reader was checked against a public BMW recording. No raw I-bus forwarding, clock setting, display editing, configuration or tuning.

[Gateway, clock and display evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/L322%20gateway%20and%20clock%20evidence.md) · [Wiring research](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/L322%20I%20bus%20through%20OBD.md) · [Recording formats and safeguards](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#pin-8-and-the-cluster)

**Claude-Persist for Mac** is available in AI connection. Enable optional USB identification during setup and use Copy USB request for a 90-second cable check. Leave the vehicle end disconnected. The helper can inspect numeric USB details while RR Diagnostics is closed. Disable that permission through setup.

**Ask in app** lets a local client request an unsaved session or propose a bench scan. Match the code and review each request. Starting a scan and sharing its results require separate confirmation. The report now shows missing CAN evidence and year-specific DS2 and MOST limits.

**Scan both CAN buses** is an experimental isolated-bench operation. It checks up to 20 candidate addresses for 2007–09 and 16 for 2010–12. A matching VIN, year and engine are required before each fault request. Stop after a request to keep partial results. See [the address evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#two-bus-survey).

The session view and MCP reports separate unknown results, negative responses and explicit zero counts by source. Try the [synthetic recording](https://github.com/jagajaga/rr-diagnostics/blob/main/tests/survey.log) in Open responses. MCP now has 16 tools. The release contains no installer or extracted JLR library.

Direct USB and macOS USB serial, both CAN routes, VIN discovery and fault reads remain experimental. Tests used replay, a virtual serial port and offline data. No physical adapter or L322 validation, full module scan, ECU writes or tuning. [Isolated bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
