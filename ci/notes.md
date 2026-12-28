Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Webasto** adds an isolated bench experiment under **USB devices → Read heater faults (DS2)** for the 2007–09 3.6 TDV8. A matching independent recording and explicit confirmation are required. The heater identity must match before reading the count and up to eight records. Tested on a software peer only. No reset or activation. [Heater guide](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/ahcm.md)

**Clock and driver display** remain read-only investigations. The app can compare recorded time values. It cannot change the clock or write to the instrument display. [Socket-only evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/L322%20clock%20through%20OBD%20alone.md)

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
