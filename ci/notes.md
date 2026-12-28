Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Read body faults (DS2)** adds five 2007–09 candidates covering body electronics, lighting, climate, the rain sensor and the steering column lock. Open a [labelled recording](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/body-ds2.md) in **Session**. Check local numbers and raw bytes in **Systems**, **Fault codes** or an approved MCP report.

Each isolated bench read needs an independent recording, exact identification reply and operator approval. Testing used a software adapter and virtual Mac serial port. The climate decoder cannot represent 130 of the 390 MY07 HVAC entries in SDD 169. Live L322 compatibility is unverified.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
