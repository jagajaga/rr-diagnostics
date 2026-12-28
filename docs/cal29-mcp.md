# Read 29-bit emissions calibration identifiers through MCP

Use an isolated bench. This check reads identifiers and calibration verification numbers (CVNs) reported by emissions controllers. It makes no adjustment and cannot certify software authenticity, determine tuning history or select firmware for installation. Physical compatibility remains unverified.

1. Connect the helper with [Ask in app](../MCP.md#share-a-diagnostic-session) and call `request_session` with `{"action":"cal29"}`. The client cannot choose an address, service, path, transport or permission. The separate `calibration` grant covers 11-bit CAN only.
2. Confirm the same eight-character code on the Mac and review the read there. The app checks service 09 support before and after the readings. It asks for advertised calibration IDs (04) and CVNs (06) and repeats the ID read where supported. No VIN is requested. Review the result on the Mac and approve sharing separately.
3. Poll `coverage` with `{}`. Wait for `app_session.state` to be `ready` with the same action and code. Stop if closed. A synthetic flag indicates a software source. Its absence cannot verify a vehicle or adapter.
4. Call `diagnose_session` with `{}`. Inspect `calibrations`, `calibration_limits` and `next_checks`. Release the grant using `request_session` with `{"action":"release"}`. The client may retain data already shared.

## Compare the records

Keep each `source` separate. Its address alone cannot establish ECU identity. The eight hexadecimal digits in `mask` describe the supported service 09 information types. Preserve leading zeros in `cvns`. Only compare by index within a single source when `paired` is true. Otherwise keep `identifiers` and `cvns` as separate lists. Compare with an independent record from the same controller, vehicle and software revision.

For an offline check use `rr-mcp --capture tests/fixtures/cal29.log`. The [synthetic example](../tests/fixtures/cal29.log) has two IDs and two CVNs from `hs0 18DAF110`, with one ID and one CVN from `hs0 18DAF118`. The same analysis works for inline `analyze_capture` inputs and approved current response recordings. A file alone cannot prove fresh acquisition.

## Relay checks

The request uses byte `L` followed by the four-byte review code. Flags must be 0 or 2 (synthetic). The helper checks the four-byte big-endian size before accepting a body of 1–32,768 UTF-8 bytes. Both peers validate the complete read. The helper also requires a nonempty calibration result. A different grant cannot satisfy this request.
