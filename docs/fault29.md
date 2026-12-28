# Read 29-bit emissions faults

Use **USB devices → Read 29-bit OBD faults** on an isolated bench. The read sends functional CAN requests. It has been exercised with software peers on Apple Silicon. The target V168 cable, 2008 TDV8 and other L322s remain unverified. For a first adapter check, [leave the vehicle end disconnected](../MCP.md#first-cable-check-with-claude-persist-for-macos).

## Review the results

**Fault codes** shows one line per responder for a validated recording. Read stored, pending and permanent numbers separately. A zero requires an explicit empty reply. An unavailable category may have been silent or refused. The same code can appear in more than one category. A reply address alone cannot identify an ECU.

Save the log and diagnostic report. Use **Session → Open responses** to review a saved recording. Check USB output and original frames if the read stopped. Partial data cannot establish full coverage. The [MCP request](fault29-mcp.md) requires separate local approval to collect and to share.

## What the driver sends

The [reader](../src/wire/fault29.rs) uses raw high-speed CAN with 29-bit identifiers at 500 kbit/s on pins 6 and 14. It requires the existing adapter identity, power and transmission checks. There is no fallback to another route, VIN request, clearing, actuator test or configuration change.

| Order | Request to 18DB33F1 | Expected data |
| --- | --- | --- |
| 1 | 01 00 | Up to eight 18DAF1xx response addresses and their four-byte support masks |
| 2 | 03 | 43 with a code count and that many two-byte stored codes from each source |
| 3 | 07 | 47 with pending codes in the same format |
| 4 | 0A | 4A with permanent codes in the same format |
| 5 | 01 00 | Same sources and masks as the first check |

The mask identifies Mode 01 support only. The optional categories can be absent, including on earlier vehicles. A negative response matching 07 or 0A with reason 11, 12 or 31 is retained as a refusal. A missing stored response, unresolved pending response, changed mask, duplicate source within a request, unrecognized negative response or malformed data ends the read. The driver uses 1.3-second collection windows and rejects consecutive frame gaps over one second. These are implementation bounds, with no timing certification.

[ISO 15765-4:2005, tables 5 and 7](https://law.resource.org/pub/us/cfr/ibr/inc/iso/iso.15765-4.2005.pdf#page=19) specifies the CAN addressing and flow control. For a valid first frame from a previously observed source, the driver sends one Continue To Send on 18DAxxF1 with block size and separation time zero. It tracks sequence numbers and outstanding transfers by source, including while another transmission is awaiting confirmation. At most 24 flow control frames are possible. A stop prevents further requests and the adapter still needs cleanup.

The service meanings follow [ISO 15031-5:2011, section 8](https://previewnorm.com/iso/ISO%2015031-5-2011%20PDF.pdf) and the [ETAS OBDonCAN overview](https://etas.services/download-center-files/products_INCA_Software_Products/etas-inca-odx-link-v7.5-users-guide-r02-en-20240628.pdf#page=31). The [synthetic peer](../src/wire/tests/fault29_tests.rs) tests interleaved responders, stop and cleanup. The received-frame log cannot independently prove which transmissions took place. For hardware validation, compare the complete request and reply sequence with an independent bench capture.
