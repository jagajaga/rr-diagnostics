# What RR Diagnostics can establish

The target vehicle is a 2008 Range Rover L322 3.6 TDV8. There is no physical ECU validation for any model. The program can inspect evidence supplied by an operator and run bounded adapter checks. It cannot certify a car as fault-free.

The [SDD and workshop audit](reports/L322%20diagnostic%20evidence%20and%20gaps.md) separates documented functions, captured evidence and unknowns. Importing SDD 169 adds English fault definitions for 57 module labels across four groups. One label can cover multiple variants. These counts cannot establish which modules are fitted.

## Evidence by system

| System | Working today | Missing for a real diagnosis or change |
| --- | --- | --- |
| Identity | Two catalogue VIN layouts, 2002–12 model-year profiles | Actual build sheet, market variations, verified VIN request |
| [Module parts](docs/module-parts.md) | Eleven recorded identifier candidates, six targeted reads tested with a software adapter and per-source comparisons | Actual 2008 module responses, reference labels, software versions and verified compatibility |
| Mongoose | USB inventory, endpoint descriptors, experimental 18E1:0104 handshake and board check, direct USB replay and virtual macOS CDC peer in tests | Target hardware revision, firmware, USB transport, wiring and independently verified read-only traffic |
| Cluster and parking aid | [Pin 8 setup and fixed DS2 reads](TECHNICAL.md#parking-aid-reference) tested against a software peer. Passive I-bus importer checked against 299 BMW frames. Paired trace timing tested on synthetic input. | Actual cable routing, module address and firmware, L322 replies, raw I-bus, clock and display control |
| Legacy serial | DS2 complete frames, split JSONL replies and echo exclusion checked against BMW recordings, KWP offline decoder | Physical interface and pins, L322-specific DS2 variant, identification and DTC schemas |
| HS/MS CAN | Separate log interfaces, experimental 11/29-bit JLR recording and fixed UDS probes on 6/14 and 3/11, offline 2010 MS-CAN capture | Physical verification, MS-CAN routing and manufacturer addressing |
| Time and display | [Clock evidence](reports/L322%20clock%20through%20OBD%20alone.md), offline calendar progression, [possible time jumps](TECHNICAL.md#clock-observations) and [display text comparisons](MCP.md#compare-labels-on-the-driver-display) on saved CAN traffic | No verified 2008 time signal, clock setter, text injection or display control |
| Webasto / AHCM | [DS2 reader and guarded bench read](docs/ahcm.md) tested on synthetic 3.6 TDV8 exchanges and a software peer. CAN reader tested on two 2010 logs. MY07 fault and test lookup. | Real 2008 heater identification, fault records, signal calibration, combustion evidence, service procedures |
| Simultaneous CAN | Two widths on each bus, stop, markers, timed clips and failure handling verified with a software peer | Physical mode, concurrent traffic, dropped frames, timing and silence |
| Symptom rules | Optional private lookup of 9,594 rules across four SDD groups, with profile and subtype checks in the app and MCP | Actual equipment, ECU identity, permissions, procedure contents and test execution |
| Two-bus survey | [2007–12 address candidates](TECHNICAL.md#two-bus-survey), conditional fault reads, stop control, serial peer simulation, per-source UDS results | Matching L322 hardware and engine, exact ECU routes, responses from modules without VIN, pre-2007 plans, DS2 and MOST |
| Manufacturer monitor | [2007–12 catalogue selection](TECHNICAL.md#manufacturer-monitor), live graphs, stop, recording and replay exercised with a software peer. The 2008 TDV8 has 27 candidate selections and 42 fields. | Physical adapter, route, ECU support for individual requests, time resolution and conversion accuracy |
| [UDS fault snapshots](docs/snapshots.md) | Saved 59 04 records and SDD field matching. Single-fault and module-wide indexed reads, fault and index rechecks, and comparisons tested with a software peer and recordings | Physical responses, module support, record layouts and scaling |
| Recorded measurements | Optional SDD 169 snapshot layouts, plots and CSV from recorded responses, model-specific filter, 2010 raw frame comparison | Verified source-to-module mapping, actual live support, paired workshop measurements |
| ECM | Experimental two-address OBD reads and six-channel polling for an isolated bench, generic response parsing, optional L322 fault help, related 3.6 references, selected petrol chart IDs | Factory DID/PID map, OBD Mode 02 freeze frames, verified live reads, cylinder balance, DPF, EGR, injector programming and adaptation |
| Twin turbos | Related-model references, generic signal comparisons on supplied samples | Native actuator feedback, sweep, calibration, boost control, ECU tuning |
| Suspension | Candidate RLM replies, recorded UDS fault status and five bulletin references | Real sensor values, operating conditions, calibration and rollback |
| ABS/DSC, transmission, transfer case, gateway | Recorded sources, UDS fault status and candidate routes where documented | Module discovery, actual-status interpretation, service routines and adaptations |
| Door modules and mirrors | Published references below | Module identification, coding, automatic folding |
| Exterior lighting | Published references below | Circuit-specific diagnosis, verified LED options and configuration |
| HVAC, audio, seats, steering, restraints, immobilizer, instrument cluster, TPMS, differential and other options | Generic log analysis if supported records exist | Module-specific support, DS2, MOST and other legacy protocols |
| Configuration and service | [Read-only SDD summary comparison](docs/configuration.md) tested on a synthetic XML file. 212 year-group reference entries across four groups with a current private SDD import | Real SDD summary validation, CCF and per-module backup, authorization, edit, verification and recovery |
| AI integration | USB metadata, operator-approved board identity sharing, app snapshots and bench scan requests, model-year evidence, SDD lookups and signal analysis | Physical actions, arbitrary ECU commands, remote vehicle access |

The [2006–09 IIDTool manual](https://www.fullfatrr.com/gallery/albums/userpics/10672/IIDToolV2.18.05-RR06.pdf) describes separate diagnostic, input/output and configuration functions. It warns that ECU control support varies. [GAP's more recent CCF guidance](https://www.gap-diagnostic.com/faq-items/how-can-i-have-access-to-the-complete-ccf-list/) says BMW-derived modules have individual settings and limits 2005–09 CCF use to entertainment. The older manual also describes CCF workflows. Neither provides a verified field for the requested 2008 mirror or lamp functions. Do not copy options from an L320 or a later L322 based on menu names.

## Twin-turbo investigation

[3.6 diesel PCM table in a later LM manual collection](https://lemon-manuals.gy/Land%20Rover/2012/Range%20Rover%20Autobiography/Repair%20and%20Diagnosis%20%28Single%20Page%29/Quick%20Lookups/DTC%20Index/Diagnostic%20Trouble%20Code%20%28DTC%29%20Indexes%20-%20Diagnostic%20Trouble%20Code%20%28DTC%29%20Indexes%20-%20Climate%20Control%20Module%20-%203.6L%20%28TDV8%29%20Diesel%20Engine%20Control%20Module/Diagnostic%20Trouble%20Code%20%28DTC%29%20Index%20%283.6L%20%28TDV8%29%20Diesel%2C%20DTC%3A%20Module%20Name%3A%20Engine%20Control%20Module%29/Engine%20Control%20Module%20%28Pcm%29%20-%203.6L%20Diesel/DTCs/) and the [related L320 3.6 workshop index](https://workshop-manuals.com/landrover/range_rover_sport_l320_2007_2013/general_information/oem_general_information/general_information_diagnostic_trouble_code_dtc_index_tdv8_3/diagnostic_trouble_code_dtc_index_tdv8_3_6l_diesel_dtc_engin/engine_control_module_ecm_3_6l_tdv8/) agree on representative A/right and B/left records. The later collection heading does not establish 2008 applicability. The tables may share underlying material. [An L322 owner case](https://www.fullfatrr.com/forum/post511591.html) documents P132B on a 3.6. A case report cannot establish the cause on another car.

| Reference group | Channel A | Channel B | Investigation |
| --- | --- | --- | --- |
| Control performance | P132B | P132E | Preserve suffix and status. Compare actuator demand with feedback under matching conditions. |
| Electrical and voltage | P132A, P132C, P0047, P0048 | P132D, P132F, P004C, P004D | Check the applicable connector, wiring and supply information before blaming the turbo. |
| Sensing and correlation | P0236–P0238, P023D | P0240–P0242, P023E | Check sensor plausibility and whether the compared pressures use the same reference. |

The manual text for P004D-11 contains conflicting circuit wording. No short direction is inferred. A high feedback signal such as P132B-22 alone does not demonstrate manifold overboost. A shared MAP reading cannot isolate a bank. Preserve original codes, engine speed, load, temperature, pressure reference, both control channels and freeze frames. Ask a qualified technician to verify the applicable test procedure before any physical actuator check. The tool has no programmed pass/fail thresholds for this engine.

## Folding mirrors

The [2008 LM mirror description](https://lemon-manuals.gy/Land%20Rover/2008/Range%20Rover%20HSE/Repair%20and%20Diagnosis/Body%20%26%20Frame/Rear%20View%20Mirrors/Rear%20View%20Mirrors/Description%20%26%20Operation/Rear%20View%20Mirrors/Exterior%20Mirrors/Notes/) identifies driver-door switch inputs, front door modules and GEM communication over P-bus. Folding depends on equipment and market. [2008 TDV8 discussion](https://www.fullfatrr.com/forum/post641602.html) and [another 2008 report](https://www.fullfatrr.com/forum/post356514.html) do not establish software activation. Separate a failed fold motor or switch from a request for lock-triggered folding. Record whether each side responds to the normal switch. Obtain the actual door module hardware and firmware identifiers before considering configuration possibilities. A reverse-dip setting is a different function.

## LED replacements

The [2008 HSE lighting description](https://lemon-manuals.gy/Land%20Rover/2008/Range%20Rover%20HSE/Repair%20and%20Diagnosis/Accessories%20%26%20Equipment/Exterior%20Lights/Exterior%20Lighting/Exterior%20Lighting/Description%20%26%20Operation/Exterior%20Lighting/Light%20Check%20Module%20%28LCM%29/Bulb%20Monitoring/) reports periodic checks on unlit lamps and continuous checking when lit. It describes an I-bus warning path and xenon exceptions. The [earlier L322 LCM description](https://workshop-manuals.com/landrover/l322-a/lighting/description/light_check_module_%28lcm%29/page_596/) corroborates the mechanism. Neither verifies a coding change for this TDV8. A retrofit warning or periodic flash can reflect lamp monitoring, even if the package says CAN-compatible. Identify the exact circuit, original bulb specification, replacement and warning timing. Compare with the correct original lamp and check the LCM record. Do not suppress a safety warning or infer that the CAN network needs repair.

## Undocumented behavior

An AI client can use compare_states on four previously recorded logs. Hold other conditions constant, repeat with changed event order and add a negative control where the state stays unchanged. A coincident bit can represent timing, a counter, another event or feedback. Even perfect correlation gives no evidence that transmitting that bit is a supported control mechanism. Preserve unknowns. A request to apply a proposed change needs verified command semantics, module identity, preconditions, backup, rollback and explicit human confirmation. The present build has no vehicle write path.
