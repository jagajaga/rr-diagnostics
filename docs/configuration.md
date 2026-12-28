# Review an SDD car configuration summary

Open **Configuration → Open summary…** and select a populated SDD `ccf_summary` XML file from a trusted diagnostic session. No connection or SDD installation is required. The summary describes what the diagnostic session recorded. It cannot restore a module.

1. Check the original VIN, date, session and vehicle outside the app. A recognized L322 VIN yields a model year and a masked identifier. The sidebar profile does not select or authenticate the source vehicle.
2. Expand **Source details**. Check the active source, roles, upload and validity codes against SDD. Review warnings before comparing values. A source may be an ECU, an as-built file or another file.
3. Filter by **Differences** or **Unavailable**. Search by group, scope, parameter name, source or value. A single setting can appear under both filters. A missing mismatch does not prove agreement. An empty value is unknown.
4. Keep the original file. **Clear** discards the local view. Changing year or engine also closes it. Opening a configuration leaves the diagnostic recording separate. [MCP access](../MCP.md#review-a-configuration-summary) requires its own setup and remains independent of the view.

## What the 2008 diesel evidence establishes

In [JLR SDD 169.00.001](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe), the L322 200700 group covers the 2008 profile. Under `COMMON_JLR_MCP_VBF_FLASH/Flash/Vbf`, the headers of `L322_200700_IPC_HI_CCF.vbf` and `L322_200700_IPC_LO_CCF.vbf` identify two instrument cluster variants as possible masters. The header of `L322_200700_PCM_DIESEL_V8_CCF.vbf` describes a diesel engine controller backup. The cluster headers separate 196 configuration bytes and 502 module-code bytes. The engine header describes a combined 698-byte area.

The 201000 group instead names the BCM as master and divides the data differently. Equal lengths do not establish interchangeable layouts. The headers are templates, with no vehicle payload, readable settings or verified diagnostic protocol. They cannot establish which modules or settings a specific L322 has. The app takes roles and values exclusively from the opened session. No field or control for the clock, instrument display or any other feature is inferred from those headers.

## Reader evidence and limits

Both `CURRENT_JLR_MCP_XML_XML/Xml` and `LEGACY_JLR_MCP_XML_XML/Xml` contain byte-identical copies of the following files in that installer.

| Reference | What the reader uses |
| --- | --- |
| `CCF_SUMMARY_TEMPLATE.xml` | Root, session, source table, parameter table and validity sections. The empty template has no settings. |
| `CCF_SUMMARY.xslt` | Active source, VIN, roles, status codes, validity messages, group and parameter titles, scope and active values. |
| `CCF_PARAMETER_MISMATCH.xslt` | Explicit differences, unavailable sources and display of numeric, raw and text values. |

An explicit mismatch identifies a source with a different value. In the absence of that mismatch, upload code 2 marks the whole source unavailable. Upload 0 alone leaves its state unknown. The reader also shows explicit per-parameter unavailability. Conflicting active sources, unknown sources, duplicated keys and contradictory row entries stop import. The app neither fetches referenced stylesheets nor executes XML instructions.

Supported input is one regular file of up to 8 MiB, UTF-8 or UTF-16 with a byte order mark for UTF-16. The reader limits the XML to 300,000 nodes, 16 sources, 4,096 settings and 32 warnings. Names and attributes are limited to 128 UTF-8 bytes, text fields to 512 and combined values to 1,024. DTDs, namespaced elements, HTML, VBF headers, as-built ZIPs and encrypted definition files are unsupported.

The [fixture](../tests/fixtures/ccf.xml) uses invented values for testing the reader, Swift interface and MCP. No original session from a physical L322 has been verified. A populated summary and the matching SDD view would allow comparison of all sources, status codes and settings. A separate verified procedure, full restorable backups, safe recovery and explicit operator approval would be required for changes. This feature has no vehicle write path.
