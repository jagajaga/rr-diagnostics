# Read 29-bit emissions faults through MCP

Use an isolated bench. The physical adapter and vehicle remain unverified. This read covers emissions responders only. It does not retrieve the VIN, clear anything or check manufacturer fault memories.

1. Connect the helper with [Ask in app](../MCP.md#share-a-diagnostic-session). Call `request_session` with `{"action":"fault29"}`. The client cannot set a bus, address, service, path or permission.
2. Match the review code with the Mac operator. Review the fixed read on the Mac and approve it there. The operator must inspect the result and approve sharing separately. The earlier `obd29` permission covers live values only.
3. Poll `coverage` with `{}`. Wait for `app_session.state` to be `ready` with the same code and action. Stop if closed. A synthetic flag indicates a software source. Its absence cannot establish hardware compatibility.
4. Call `diagnose_session` with `{}`. Check the `fault29` object and `faults` list. Release the grant using `request_session` with `{"action":"release"}`. The client may retain data already shared.

## Interpret the evidence

Each key of `fault29.sources` identifies a reply address. The mask is the eight hexadecimal digits of its opening and closing service 01 PID 00 reply. Stored, pending and permanent counts correspond respectively to services 03, 07 and 0A. **Zero requires an explicit empty reply. A null count means unavailable.** Silence and some refusals are possible for the latter two services. Keep each address and each category separate. The same code can appear in more than one category. In `faults` the numeric `service` is the response byte, respectively 67, 71 or 74 in decimal. The summary includes the first 100 fault records. Check `fault_count` before assuming the list is complete.

For the complete list use `fault29.codes` by address and category, including when the general summary reaches 100 rows. An empty array records an explicit zero and null records missing evidence. The `fault29.refusals` object includes only addresses that returned a recognized negative response, with the numeric reason under the corresponding category. A missing count without a refusal means no matching reply was recorded. See the [request sequence](fault29.md).

The [synthetic recording](../tests/fixtures/fault29.log) has three stored, one pending and one permanent record at `hs0 18DAF110`. At `hs0 18DAF118` it has zero stored and pending codes, and no permanent result. Inspect it offline with `rr-mcp --capture tests/fixtures/fault29.log`. Approved current response logs and inline `analyze_capture` inputs receive the same checks. Raw CAN mode cannot supply this result. A file alone cannot prove a fresh exchange.

## Local relay

The request uses byte `J` followed by the four-byte review code. Flags must be 0 or 2 (synthetic). The four-byte big-endian size is checked before accepting a body of 1–131,072 UTF-8 bytes. Both peers validate the [fixed read sequence](../src/wire/fault29.rs) independently. Failed validation or a different grant cannot satisfy this request.
