# Webasto heater evidence on the 2008 3.6 TDV8

JLR Classic lists the same diesel service heater, **JEC000300** at diagram position 9J294, for both [through 2009](https://parts.jaguarlandroverclassic.com/parts/index/part/id/17.52085.52145.35331/brand/land-rover/) and [from 2010](https://parts.jaguarlandroverclassic.com/parts/index/part/id/21.52363.52443.26866/brand/land-rover/). Check the fitted label, VIN and controller software before assuming interchangeability. A common service part can be reached through different vehicle networks.

The documented 2008 diesel diagnostic path differs from the method used on the 2010 car in the [TERRANZ recordings](https://github.com/TERRANZ/l322FBHMonitor/tree/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures). The [diesel V8 drawing, section 412-02, p. 69](https://www.scribd.com/document/583601484/RANGE-ROVER-VIN-239036-onwards-SERVICE-LHD-311006) connects heater H115 to the cluster and front climate controller on the K-bus. The [Blackbox network table](https://www.blackbox-solutions.com/site/product?sku=SM131) identifies DS2 diagnostics. Its [SM074 coverage](https://www.blackbox-solutions.com/site/product?sku=SM074) lists diesel L322s from 2002 through 2009, including fault memory and data such as combustion sensor resistance and supply voltage. This is coverage reported by another tool. **No live heater operation has been verified in RR Diagnostics.** Neither a direct heater W-bus connection at the diagnostic socket nor the 2010 CAN addresses can be inferred from this evidence.

[GAP’s function selector](https://www.gap-diagnostic.com/products/iidtool/) for L322 and 2008 lists fault access and configuration for FBH. The same table lists heater enable and parking heater values under HVAC. A climate controller requesting heat cannot establish that the burner ignited. These entries are model-year references and give no wire format.

## Review a recording

Open a complete independently obtained serial recording in **Session → Open responses**. The first line must contain the seven fields illustrated by [the synthetic fixture](../tests/fixtures/ahcm.jsonl). Keep the original data. Use the actual vehicle VIN and observed module address. The example VIN, address, timing, records and checksums are generated for tests only. Never replay the fixture. The app supplies no heater request or control through this reader.

* Use a version 1 `session` header, `DS2`, pin 8, module `AHCM` or `FBH`, and origin `reference` for an independent recording. The VIN label must match the supported 2007–09 3.6 TDV8 profile. It cannot establish the identity of the responding ECU. Origin `synthetic` keeps test evidence labelled. Neither label is authenticated.
* Each subsequent JSON line has a nondecreasing `t` in seconds, `dir` of `tx` or `rx` and hexadecimal `data`. Use one complete request per TX record. RX can include one exact local echo and can span multiple records. The reply must complete within five seconds. The recording can be up to 64 KiB.
* The reader accepts optional identification, a count exchange, then one exchange per numbered entry at the same observed address. It checks DS2 length, XOR, acceptance, sequence, repeated count and record size. This strict subset can reject legitimate variants. Missing, malformed or conflicting data prevents interpretation of the entire heater exchange. Generic DS2 frames can still be inspected.
* An explicit zero count produces a labelled zero-record observation. An empty candidate list alone cannot establish that the memory was read. A successful interpretation supplies the two-byte local number and a possible occurrence byte. The byte's semantics and any current fault status remain unverified. Keep these records separate from standard OBD codes and UDS status masks.

The layout is based on the [AHCM to FBH association](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/knowledge/documented/kline_fault_memory_methods.json#L195-L228), [DS2 pin and fault memory investigation](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0029-k-line-ds2-and-kwp2000-for-the-legacy-buses.md#amendment-2026-12-19-the-pin-sdd-opens-the-twelve-fault-memories-and-the-two-blocks) and [software test conversation](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/ds2/src/fault_memory.rs#L644-L655). The repeated count is a restriction derived from that example. The address and reply semantics need corroboration with a matching car and a known-good diagnostic report.

## Guarded bench read

Use **USB devices → Read heater faults (DS2) → Open reference** only with an isolated bench and independently verified adapter routing and electrical settings. This experiment has passed software peer tests only. Never connect pin 8 directly to the heater bus. The procedure can wake hardware.

1. Select the matching 2007–09 3.6 TDV8 profile. Use a known-good independent reference as described above, with identification first and zero to eight complete fault records. Each reply must end after its request and before the next request. The identification must contain at least two payload bytes and be distinguishable from the subsequent replies. The VIN and origin are operator labels. The app cannot authenticate either.
2. Check the displayed VIN, address, expected identification, transport and permitted reads against the bench equipment. **Review and run** requires explicit confirmation. The engine generates only the permitted request forms at the observed address. It has no default heater address. Imported synthetic files and the app’s own recordings cannot enable a read.
3. Identification must match exactly before the count request. The current count cannot exceed the number demonstrated in the reference. A zero-record reference allows only identification and count. A change of count during a read, duplicate record or malformed reply stops the sequence. Stop prevents further requests once observed. An in-flight exchange can finish.
4. Save the response log. Completed exchanges carry the origin `recording`. Partial logs marked `incomplete` remain unsuitable for heater interpretation. Compare the candidate numbers with the independent report before drawing conclusions.

An [MCP heater request](../MCP.md#request-a-ds2-fault-read) needs the same independent reference and operator review. Only the Mac chooses the file and transport. Sharing a completed recording requires a second approval. No reset, unlock, priming, activation or write is available.

## Check the manufacturer references

With [the private SDD 169 index](../README.md#add-the-local-jlr-library), select 2008 and 3.6 TDV8 and search `AHCM`. This model group contains 45 heater fault entries and 27 linked conditional test references across 18 codes. These include electrical faults, supply cut-off, overheating and combustion interruptions. Compare the full local number **and** reporting module. A fault code alone cannot establish which part needs replacement. The priming reference in the service catalogue does not provide an executable procedure.

For later CAN logs the [2010 monitor](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/firmware/fbh-status-esp8266/README.md) and [generic SDD field interpretation](../TECHNICAL.md#recorded-measurements) disagree on 28 of 128 status readings in one recording. Without an independent combustion reference, neither interpretation can confirm a lit flame on this vehicle.

## Compare the 2010 recordings

Use **Session → Open raw CAN** with the [17:27 control](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_172701.csv) and [19:50 diagnostic session](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_195036.csv) separately. Select **View channels** to plot and export matched samples. The author’s status node actively polls the heater. An ordinary passive recording can contain no such exchange even on a working heater. RR Diagnostics sends none of these requests.

The independent decoder recognizes the specific eight-byte single-frame shapes in the [monitor documentation](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/firmware/fbh-status-esp8266/README.md) and [capture analysis](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/fbh_decode.py). It looks for a preceding 733 request and matching 73B reply on the same recorded channel. A time difference greater than zero and at most 250 ms, matching identifier, no intervening frame on either diagnostic ID, no intervening sequence break and matching observed padding are required. The logger CSV preserves padded identifiers without proving their width. Known extended IDs and hs0 are excluded. Timing cannot prove ownership of a response.

| Recorded field | Requests | Replies | Matched pairs | Interpretation |
| --- | ---: | ---: | ---: | --- |
| 982F | 113 | 125 | 94 | Possible fan value, raw range 0–197. No verified percent conversion. |
| 9831 | 137 | 129 | 112 | Raw counter candidate. No calibrated pump or fuel flow measurement. |
| 9A06 | 129 | 128 | 107 | First word and two competing bits. Each matched pair gives three samples. |

The later log yields **313 pairs and 527 samples**, excluding one equal-time pair. Totals include unmatched requests and replies. The monitor bit is high in 65 status replies and the SDD bit in 93. The earlier capture has no matching diagnostic exchange. No state is inferred from silence, an idle fan, missing packets or the last sample. Neither file establishes ignition, cooldown or correct operation on a 2008 TDV8.

To repeat the two-file check, set RR_2010_CSV to the second file and RR_2010_CONTROL to the first, then run `cargo test --locked --lib capture::heater_can -- --ignored`. No source code or capture from TERRANZ ships in the application.
