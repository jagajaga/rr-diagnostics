Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**AI connection** now accepts [MCP requests for DS2 fault reads](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-ds2-fault-read) on 2007–09 profiles. Choose an independent local reference for the parking aid, one of five body controllers or the 3.6 TDV8 auxiliary heater. Check the module, address and identification bytes before approving. Sharing the new result requires separate approval and includes its VIN label and controller identity.

**Stop after request** now covers the parking aid as well. If the read stops or USB cleanup fails, the recording cannot satisfy the request. [Testing](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#ds2-read-approval) used software peers. No active read has been validated on an L322.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
