Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

The new **Test references** tab and MCP tool **list_pinpoints** connect faults to symptom paths, subtype descriptions and candidate test IDs. The importer checks 9,594 rules across four year groups. Unknown equipment and session conditions remain visible. Test instructions and execution are unavailable.

Use **Code index → Fault codes → Update library** with your authorized SDD 169.00.001 installer to update an older library. Restart connected clients after updating. MCP now has 15 read-only tools. The release contains no installer or extracted JLR library. Raw CAN supports logger CSV with sequence gap reporting.

Open responses now accepts classical DS2 frames and version 1 serial JSONL. Framing and echo rejection were checked against BMW E36 recordings. L322 fault meanings remain unknown on DS2. This release adds build warnings for 2004 and 2006 and a [detailed network and data report](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/L322%20legacy%20networks%20and%20SDD%20tables.md).

Direct USB and macOS USB serial, both CAN routes, VIN discovery and fault reads remain experimental. Tests used replay, a virtual serial port and offline data. No physical adapter or L322 validation, full module scan, ECU writes or tuning. [Isolated bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
