Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This release is signed with Developer ID, notarized by Apple and includes the notarization ticket.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Passive vehicle identification** checks for repeated VIN fragments observed on one 2008 3.6 TDV8. Look in Configuration → Raw CAN for the suggested profile and coverage. [How the two sources were checked](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/configuration.md#passive-identification-on-the-2008-36-tdv8). No automatic profile changes or new permissions.

**2008 3.6 TDV8** now checks both cluster and suspension VINs before continuing an address scan when the first two addresses are busy or silent. The optional SDD index can decode a matching stored suspension snapshot. These changes have been tested offline. Live coverage remains unverified.

**Watch HS traffic** in USB devices compares 12 windows of CAN traffic over USB serial. It requests listen mode and sends no diagnostic payloads. Save the raw recording before another check. See [what the counts mean](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#investigating-a-silent-controller).

**Investigating missing replies** in USB devices includes two [experimental bench checks](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#investigating-a-silent-controller). Check OBD protocol records each attempted CAN format and preserves silent windows. Read HS software IDs checks the 2008 3.6 TDV8 cluster VIN before asking the engine, gearbox and ABS candidates for software numbers. The 29-bit emissions reader also keeps listening to other responders after a refusal. Both new checks require local approval and still need hardware validation.

**In-app updates** are available under RR Diagnostics → Check for Updates… Enable daily checks if desired. Installation requires confirmation. Versions through 0.3.71 need one manual upgrade. Quit the old app and open the new copy from Applications. If the helper was in a temporary location, set up your AI client again and restart it.

**Open at login and reconnect.** Choose **AI connection → Session requests → Remember** once. Allow RR Diagnostics in Login Items if macOS asks. The app accepts fresh requests on launch. Your previous approvals and shared recordings stay closed. **Off** revokes the session and stops automatic listening. **Allow until quit** keeps access temporary. [How startup works](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#remember-local-requests).

**One approval for a disconnected adapter.** The updated Copy USB request can ask for the [guided check](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#one-approval-for-a-disconnected-adapter). Match the code and confirm the vehicle end is unplugged. One click checks the board, starts the installed firmware if needed, requests pin 8 and both CAN listen settings, closes the channels and shares a limited result. No firmware image is written.

If Direct USB is busy, the app now points to USB serial when one matching port exists. Restart the app and AI client after upgrading. The helper exposes request scopes in coverage.

**Vehicle access remains unverified.** The combined check was tested with software peers. [Physical observations and remaining bench tests](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/serial-board.md). Keep the vehicle disconnected. No ECU writes or tuning.
