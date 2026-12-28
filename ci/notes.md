Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Systems → Scan by address…** checks 20 candidate addresses for 2007–09 or 16 for 2010–12. After a matching vehicle VIN, the app can request faults from an address that omitted its own VIN or refused the VIN read with code 11 or 31. The [scan rules](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#scan-faults-by-address) explain when it skips a read or stops.

**Systems** and reports show which addresses returned faults, an empty list, a refusal or no response. A reply alone cannot identify the fitted module. MCP clients can request the scan with action `address`. Starting the read and sharing its result require separate approvals.

Testing used a software adapter, a Mac virtual serial port and read replies from a Discovery 4 recording. Live L322 compatibility remains unverified.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
