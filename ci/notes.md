Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This release is signed with Developer ID, notarized by Apple and includes the notarization ticket.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**TDV8 telemetry** · The engine measurement reader handles the padded VIN response observed on the 2008 diesel. Both bank airflow fields passed tests with the SDD 169 catalogue and a simulated controller. Their availability on the vehicle is unverified.

**New in Session** · Choose Record dashboard on the 2008 3.6 TDV8 profile while parked. Let the three-minute recording finish to search automatically for minute changes. Optional marks on at least three visible changes now test for multi-bit patterns and brief messages. Review results in the app, report or an approved MCP session. The recorder requests listen mode. This longer workflow still needs a vehicle trial. It cannot set the clock or write text.

**Open Systems, connect USB, then connect the parked car.** The 2008 3.6 TDV8 profile now starts its read-only scan automatically after power and VIN checks. Use ignition II with the engine off. Close other diagnostic tools. macOS may ask to allow the accessory. No AI setup or USB discovery request is required.

**See progress and stop at any time.** The app checks 20 candidate addresses. A silent system remains unknown. The reader now handles padded, blank and partial VIN replies and repeated engine fault records. A native reader reached the engine, gearbox and ABS on one parked 2008 TDV8. The updated app still needs a full vehicle retest. It can wake controllers. No clearing, programming or tuning.

**Saved on this Mac.** Open Session → Saved scans to find recordings. They can contain the VIN. A connected AI client needs separate permission to receive data. Turn Automatic off in Systems for manual tests. [How automatic connection works](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#automatic-connection)

**Updates** are available under RR Diagnostics → Check for Updates… Versions through 0.3.71 need one manual upgrade. After updating, restart the app and any configured AI client.
