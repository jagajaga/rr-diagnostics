import SwiftUI

// A source is the exact interface and identifier in a capture. A route is only
// a candidate, even if an address and a VIN response coincide.
struct SourceIndex {
  var groups = [String: [Int]]()
  var parts = [String: [ModulePart]]()
  var obdFrames = [String: [ObdFrame]]()
  var packets = [String: Int]()
  var serialEvidence = [String: [String]]()
  var uds = [String: UdsSource]()
  var signals = [String: Set<String>]()
  var replyCounts = [String: [UInt8: UInt8]]()
  var identity: Profile?
  var warnings = [String]()
  init(_ a: Analysis? = nil) {
    guard let a else { return }
    if a.vins.count == 1 { identity = identify(vin: a.vins[0]) }
    if let search = a.vinSearch {
      identity = search.profile
      if identity == nil { warnings.append("VIN search unconfirmed") }
    } else if a.vins.count > 1 {
      warnings.append("Multiple VINs")
    } else if !a.vins.isEmpty && identity == nil {
      warnings.append("Unrecognized VIN")
    }
    if a.scanOutcome?.operation == "address" && a.addressResults.isEmpty {
      warnings.append("Address scan unconfirmed")
    }
    if a.truncated {
      warnings.append(a.clipStatus == "partial" ? "Partial recording" : "Truncated")
    }
    if a.damaged > 0 { warnings.append("\(a.damaged) malformed") }
    if a.skipped > 0 { warnings.append("\(a.skipped) unknown") }
    if a.sequenceGaps > 0 { warnings.append("\(a.sequenceGaps) sequence gaps") }
    for p in a.packets {
      packets[p.source, default: 0] += 1
      if p.source.hasPrefix("I-bus ") || p.source.hasPrefix("DS2 ") {
        if let text = p.description {
          if text.hasPrefix("PAM candidate") || text.hasPrefix("AHCM candidate") {
            serialEvidence[p.source, default: []].append(text)
          } else if text.hasPrefix("Pin 8 window") || text.hasPrefix("BMW display time candidate")
            || text.hasPrefix("BMW time input candidate") {
            serialEvidence[p.source] = ["Last in file · " + text]
          }
        }
        continue
      }
      // Only count positives already validated by the response decoder.
      guard a.clipStatus == nil, p.description != nil, p.bytes.count >= 2 else { continue }
      let service = p.bytes[0]
      if [0x43, 0x47, 0x4A, 0x58].contains(service) {
        replyCounts[p.source, default: [:]][service] = p.bytes[1]
      }
    }
    for (i, f) in a.faults.enumerated() { groups[f.source, default: []].append(i) }
    for row in a.udsSources { uds[row.source] = row }
    parts = Dictionary(grouping: a.moduleParts, by: \.source)
    obdFrames = Dictionary(grouping: a.obdFrames, by: \.source)
    for r in a.samples { signals[r.source, default: []].insert(r.signal) }
  }
  var ordered: [String] {
    packets.keys.sorted { a, b in
      let ca = groups[a]?.count ?? 0
      let cb = groups[b]?.count ?? 0
      return ca != cb ? ca > cb : a < b
    }
  }
  func reported(_ source: String) -> [String] {
    if let evidence = serialEvidence[source] { return evidence }
    guard let counts = replyCounts[source] else { return [] }
    var lines = [String]()
    let obd: [(UInt8, String)] = [(0x43, "Stored"), (0x47, "Pending"), (0x4a, "Permanent")]
    if obd.contains(where: { counts[$0.0] != nil }) {
      lines.append(
        "Last OBD counts · "
          + obd.map { sid, label in
            label + " " + (counts[sid].map { String($0) } ?? "unknown")
          }.joined(separator: " · "))
    }
    if let count = counts[0x58] { lines.append("Last KWP candidate · \(count) records") }
    return lines
  }
  func result(_ source: String) -> String {
    guard let n = packets[source] else { return "No data" }
    if let c = groups[source]?.count { return c == 1 ? "1 record" : "\(c) records" }
    if obdFrames[source] != nil { return "OBD frame" }
    if let rows = parts[source] {
      return rows.contains(where: { $0.conflict }) ? "Conflict" : "Parts"
    }
    if let u = uds[source] {
      if u.lastNegative != nil { return "Negative" }
      if u.lastRecordCount == 0 { return "0 in reply" }
      if u.vinReply { return "VIN only" }
    }
    if replyCounts[source] != nil { return "0 in reply" }
    return n == 1 ? "1 packet" : "\(n) packets"
  }
  func title(_ source: String) -> String {
    guard let code = uds[source]?.moduleCandidate else { return source }
    return Self.names[code] ?? code
  }
  // Unknown acronyms stay verbatim. These labels never select a wire request.
  static let names = [
    "PCM": "Powertrain", "TCM": "Transmission", "TCCM": "Transfer case",
    "RLM": "Air suspension", "SASM": "Steering angle", "RCM": "Restraints",
    "OCS": "Occupant sensing",
    "RDCM": "Rear differential", "TPM": "Tyre pressure", "PBM": "Parking brake",
    "IPC": "Instrument cluster",
    "VDM": "ABS and traction control", "ABS": "Anti-lock brakes", "RHVAC": "Rear climate",
    "ACM": "Audio", "ATCM": "Terrain response",
    "AAM": "Audio amplifier", "APIM": "Accessory interface",
    "DABM": "Digital radio", "DACMC": "Digital audio C",
    "FEM": "Front entertainment", "REM": "Rear entertainment",
    "SRM": "Satellite audio", "TEL": "Telephone", "TVM": "Television", "CDP": "CD player",
  ]
}

extension Fault {
  private var obdClass: String? {
    switch service {
    case 0x43: return "Stored"
    case 0x47: return "Pending"
    case 0x4a: return "Permanent"
    default: return nil
    }
  }
  var listTitle: String {
    guard let obdClass else { return code }
    return code + "  ·  " + obdClass
  }
  var category: String {
    if let obdClass { return "OBD · " + obdClass }
    switch service {
    case 0x59: return "UDS · 59 02"
    case 0x58: return "KWP candidate"
    default: return "Unclassified"
    }
  }
  var statusFlags: [String] {
    guard service == 0x59, let status, let availability else { return [] }
    let labels = [
      "Test failed", "Failed this operation cycle", "Pending", "Confirmed",
      "Test incomplete since clear", "Failed since clear", "Test incomplete this cycle",
      "Warning indicator requested",
    ]
    return labels.enumerated().compactMap { bit, label in
      (status & availability & (1 << bit)) != 0 ? label : nil
    }
  }
  var statusText: String {
    guard let status else { return category }
    var text = category + String(format: " · Status %02X", status)
    if service == 0x59, let availability { text += String(format: " · Mask %02X", availability) }
    return text
  }
}

extension ClockInput {
  static let caution = "BMW reference only. Timing cannot confirm a clock change or an OBD route."
  var entry: String {
    entered + (alternative.map { " or " + $0 } ?? "")
  }
  var timing: String {
    let time = seconds.map { String(format: "%.6f s", $0) } ?? "Untimed"
    var line = "Packet \(packet + 1) · " + time
    if let tx = pin8Request, let rx = pin8Reply {
      line += " · Between pin 8 packets \(tx + 1) and \(rx + 1)"
    }
    return line
  }
  var displays: String {
    guard comparisonAvailable else { return "Comparison withheld · check timestamps and recording integrity." }
    return "Display within 5 s · Before \(before ?? "unknown") · After \(after ?? "unknown")"
  }
}

extension ObservedExchange {
  static let caution = "UDS candidates only. Timing and matching bytes cannot prove an effect. Never replay these frames."

  var requestSource: String { bus + " " + requestId }
  var replySource: String { bus + " " + replyId }
  var routeLabel: String { requestSource + " → " + replyId }
  var operationLabel: String {
    let name: String
    switch service {
    case "22": name = "Data read"
    case "2E": name = "Data write"
    case "2F": name = "I/O control"
    case "31": name = "Routine"
    default: name = "Service"
    }
    let parameter = control.isEmpty ? "" : " · Control " + control
    return name + " · " + service + " / " + identifier + parameter
  }
  var responseLabel: String {
    var parts = [outcome]
    if pending > 0 { parts.append("\(pending) pending") }
    if !readback.isEmpty { parts.append("Readback · " + readback) }
    return parts.joined(separator: " · ")
  }
  var spanLabel: String {
    String(format: "%.6f → %.6f s", started, finished)
  }
  var nearby: String {
    func when(_ delta: Double, _ event: String) -> String {
      if delta == 0 { return "at " + event }
      return String(format: "%.3f s", abs(delta)) + (delta < 0 ? " before " : " after ") + event
    }
    var parts = [String]()
    if let marker, let delta = markerDelta {
      parts.append("Request " + when(delta, "marker #\(marker)"))
    }
    if let calendarSource, let delta = calendarDelta {
      parts.append("Time jump on " + calendarSource + " " + when(delta, "final reply"))
    }
    return parts.joined(separator: " · ")
  }
  var evidence: String {
    [spanLabel, routeLabel, operationLabel, responseLabel, nearby]
      .filter { !$0.isEmpty }.joined(separator: " · ")
  }
}

extension CalendarStep {
  static let caution = "The link to the dashboard clock and the setting method are unverified."
  var shiftLabel: String { String(format: "%+lld s", shiftSeconds) }
  var timing: String {
    let stamp = String(format: "First new reading at %.3f s", time)
    guard let marker, let delta = markerDelta else { return stamp }
    let distance = String(format: "%.3f s", abs(delta))
    if delta == 0 { return stamp + " · At marker #\(marker)" }
    return stamp + " · \(distance) \(delta < 0 ? "before" : "after") marker #\(marker)"
  }
  var frameSummary: String {
    let elapsed = String(format: "%.3f s", gapSeconds)
    return "\(framesBefore) frames before · \(framesAfter) after · \(elapsed) elapsed between readings"
  }
}

extension BodyFault {
  var statusHint: String {
    guard let presentBit else { return "Status unknown" }
    return presentBit ? "Possible present flag set" : "Possible present flag clear"
  }
  var details: String {
    var parts = ["Raw " + raw, statusHint]
    if let occurrences { parts.append("Possible count \(occurrences)") }
    return parts.joined(separator: " · ")
  }
  var location: String { block == 0 ? "Single reply" : "Block \(block)" }
  var evidence: String { "\(location) · \(code) · \(details)" }
}

extension BodyMemory {
  var heading: String { "\(module) candidate · \(source)" }
  var originLabel: String { "File label · \(year) \(engine) · \(origin)" }
  var summary: String {
    if faults.isEmpty { return "No records in this reply. Vehicle condition unknown." }
    return faults.count == 1 ? "1 local code candidate" : "\(faults.count) local code candidates"
  }
  static let caution = "Module identity, code meanings and current fault status are unverified."
  var limits: String {
    guard module == "HVAC" else { return Self.caution }
    return Self.caution + " The candidate HVAC code mask cannot represent 130 of 390 MY07 HVAC codes in SDD 169."
  }
  var reportLines: [String] {
    [heading, originLabel, summary, limits] + faults.map(\.evidence)
  }
  func definitions(in db: Sdd, code: String) -> [String] {
    db.search(year: year, engine: engine, query: code).filter {
      $0.group == "MY07" && $0.module == module && $0.code.caseInsensitiveCompare(code) == .orderedSame
    }.map(\.description)
  }
}

struct BodyEvidence: View {
  @ObservedObject var s: Session
  let memory: BodyMemory

  var body: some View {
    let matches = s.profile.year == memory.year && s.profile.engine == memory.engine
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Text(memory.heading).font(.headline)
        Spacer()
        Text(memory.summary).foregroundStyle(amber)
      }
      Text(memory.originLabel).foregroundStyle(.secondary)
      Text(memory.limits).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      if !matches {
        Text("The file label differs from the selected profile. SDD lookup is disabled.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      ForEach(memory.faults.indices, id: \.self) { i in
        let entry = memory.faults[i]
        Divider()
        HStack(spacing: 12) {
          Text(entry.code).font(.body.monospaced().bold()).textSelection(.enabled)
          Text(entry.location).foregroundStyle(.secondary)
          Text(entry.details).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
        }
        if matches, let db = s.sdd {
          let hits = memory.definitions(in: db, code: entry.code)
          if hits.isEmpty {
            Text("No matching MY07 \(memory.module) definition.").foregroundStyle(.secondary)
          }
          ForEach(hits.indices, id: \.self) { i in
            Text(hits[i]).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
          }
        }
      }
      if matches, s.sdd != nil {
        Button("Browse \(memory.module) codes") {
          s.query = memory.module
          s.libraryTab = .faults
          s.page = .library
        }
      }
    }.card()
  }
}

extension ReadinessSource {
  static let incomplete = "Readiness unavailable. Check the original replies and adapter output."
  static let scope = "Completion alone cannot prove a pass. Read fault codes separately. ECU identity is unverified."
  var lamp: String { mil.map { $0 ? "MIL on" : "MIL off" } ?? "MIL unknown" }
  var countLabel: String { dtcCount.map { "DTC count \($0)" } ?? "DTC count unknown" }
  var layout: String { family == "Unknown" ? "Unknown layout" : "\(family) layout" }

  var counters: [String] {
    var values: [String] = []
    if let warmUps { values.append("\(warmUps) warm-ups") }
    if let distanceKm { values.append("\(distanceKm) km") }
    if let clearMinutes { values.append("\(clearMinutes) min") }
    var lines: [String] = []
    if !values.isEmpty { lines.append("Since clear · " + values.joined(separator: " · ")) }
    if let milMinutes { lines.append("Run time with MIL on · \(milMinutes) min") }
    return lines
  }

  var reportLines: [String] {
    var lines = [[source, layout, lamp, countLabel].joined(separator: " · ")]
    lines += counters
    lines += sinceClear.map { "Since clear · " + $0 }
    lines += thisCycle.map { "This drive cycle · " + $0 }
    return lines + notes
  }
}

struct ReadinessEvidence: View {
  let analysis: Analysis
  var filter: String = ""

  private func tests(_ title: String, _ lines: [String]) -> some View {
    VStack(alignment: .leading, spacing: 5) {
      Text(title).font(.callout.bold()).foregroundStyle(.secondary)
      if lines.isEmpty {
        Text("No monitor details").foregroundStyle(.secondary)
      } else {
        ForEach(lines.indices, id: \.self) { i in
          Text(verbatim: lines[i]).foregroundStyle(lines[i].hasSuffix(" · incomplete") ? amber : Color.primary)
        }
      }
    }.frame(maxWidth: .infinity, alignment: .leading)
  }

  var body: some View {
    let rows = analysis.readiness.filter { filter.isEmpty || $0.source.localizedCaseInsensitiveContains(filter) }
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Text("Emissions readiness").font(.headline)
        Spacer()
        Text("29-bit · MODE 01").tagText()
      }
      Text(ReadinessSource.scope).font(.callout).foregroundStyle(.secondary)
      if analysis.readiness.isEmpty {
        Text(ReadinessSource.incomplete).foregroundStyle(amber)
      } else if rows.isEmpty {
        Text("No readiness sources match this filter.").foregroundStyle(.secondary)
      } else {
        ForEach(rows, id: \.source) { row in
          Divider()
          HStack(spacing: 12) {
            Text(row.source).font(.body.monospaced().bold()).foregroundStyle(mint)
            Text(row.layout).foregroundStyle(.secondary)
            Spacer()
            Text(row.lamp).tagText(row.mil == false ? mint : amber)
            Text(row.countLabel).monospacedDigit()
          }
          if !row.sinceClear.isEmpty || !row.thisCycle.isEmpty {
            HStack(alignment: .top, spacing: 20) {
              tests("Since clear", row.sinceClear)
              tests("This drive cycle", row.thisCycle)
            }
          }
          if !row.counters.isEmpty {
            Text(row.counters.joined(separator: "\n")).lineSpacing(4).monospacedDigit()
          }
          if !row.notes.isEmpty {
            Text(row.notes.joined(separator: "\n")).foregroundStyle(amber).font(.callout)
          }
        }
      }
    }.fixedSize(horizontal: false, vertical: true).textSelection(.enabled).card()
  }
}

extension CalibrationSource {
  // A responder may return several CVNs for one ID. Never zip unequal or unconfirmed lists.
  var calibrationPairs: [(id: String, cvn: String)] {
    guard paired, identifiers.count == cvns.count else { return [] }
    return zip(identifiers, cvns).map { (id: $0.0, cvn: $0.1) }
  }
  var unpairedLines: [String] {
    guard calibrationPairs.isEmpty else { return [] }
    if identifiers.isEmpty && cvns.isEmpty { return ["No calibration values reported"] }
    return ["No confirmed pairing"] + identifiers.map { "CALID  " + $0 } + cvns.map { "CVN  " + $0 }
  }
  static let scope = "Emissions software only. Pairs follow reply order. ECU identity, factory software and tuning history remain unverified."
  static let incomplete = "Calibration read unconfirmed. Check the packets and adapter output."
}

struct CalibrationEvidence: View {
  let analysis: Analysis
  let filter: String
  var body: some View {
    let rows = analysis.calibrations.filter { filter.isEmpty || $0.source.localizedCaseInsensitiveContains(filter) }
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Text("Calibration IDs and verification numbers").font(.headline)
        Spacer()
        Text(analysis.calibrationRoute + " · MODE 09").tagText()
      }
      if analysis.calibrations.isEmpty {
        Text(CalibrationSource.incomplete).foregroundStyle(amber)
      } else if rows.isEmpty {
        Text("No calibration sources match this filter.").foregroundStyle(.secondary)
      } else {
        ForEach(rows, id: \.source) { row in
          Divider()
          HStack(alignment: .top, spacing: 20) {
            VStack(alignment: .leading, spacing: 4) {
              Text(row.source).font(.body.monospaced().bold()).foregroundStyle(mint)
              Text("Mask " + row.mask).font(.caption.monospaced()).foregroundStyle(.secondary)
            }.frame(width: 118, alignment: .leading)
            let pairs = row.calibrationPairs
            if pairs.isEmpty {
              Text(row.unpairedLines.joined(separator: "\n")).font(.callout.monospaced())
                .foregroundStyle(amber)
            } else {
              VStack(alignment: .leading, spacing: 5) {
                ForEach(pairs.indices, id: \.self) { i in
                  HStack(spacing: 10) {
                    Text("CALID").foregroundStyle(.secondary)
                    Text(pairs[i].id).font(.body.monospaced()).frame(width: 174, alignment: .leading)
                    Text("CVN").foregroundStyle(.secondary)
                    Text(pairs[i].cvn).font(.body.monospaced())
                  }
                }
              }
            }
          }
        }
        Text(CalibrationSource.scope).font(.callout).foregroundStyle(.secondary)
      }
    }.fixedSize(horizontal: false, vertical: true).textSelection(.enabled).card()
  }
}

extension AddressResult {
  var noLocalVIN: Bool { identity != "matched" }
  var vinLabel: String {
    switch identity {
    case "matched": return "VIN matched"
    case "refused": return "VIN refused" + (vinNrc.map { String(format: " · %02X", $0) } ?? "")
    case "blank": return "Blank VIN"
    case "partial": return "Partial VIN"
    case "silent": return "No VIN reply"
    default: return "VIN unknown"
    }
  }
  var faultLabel: String {
    switch faultResponse {
    case "records":
      guard let records else { return "Count unknown" }
      return String(records) + (records == 1 ? " record" : " records")
    case "empty": return "0 in reply"
    case "silent": return "No fault reply"
    case "refused": return "Read refused" + (faultNrc.map { String(format: " · %02X", $0) } ?? "")
    case "skipped": return "Read skipped"
    default: return "Unknown"
    }
  }
  var evidence: String { "\(source) · \(module) candidate · \(vinLabel) · \(faultLabel)" }
}

extension Analysis {
  var addressSummary: String? {
    guard scanOutcome?.operation == "address" else { return nil }
    guard !addressResults.isEmpty else {
      return "Address scan unconfirmed. Check the original replies and adapter output."
    }
    let answered = addressResults.filter { $0.records != nil }
    let unconfirmed = answered.filter { $0.noLocalVIN }.count
    return "Address scan · \(answered.count) of \(addressResults.count) returned fault lists · \(unconfirmed) without a matching VIN"
  }

  var isReadinessRead: Bool { scanOutcome?.operation == "readiness29" }

  var readinessLines: [String] {
    guard isReadinessRead else { return [] }
    var lines = ["", "Emissions readiness · Mode 01 · 29-bit", ReadinessSource.scope]
    if readiness.isEmpty { lines.append(ReadinessSource.incomplete) }
    for source in readiness { lines += source.reportLines }
    return lines
  }

  var isCalibrationRead: Bool {
    scanOutcome?.operation == "calibration" || scanOutcome?.operation == "cal29"
  }
  var calibrationRoute: String { scanOutcome?.operation == "cal29" ? "29-bit" : "11-bit" }

  var calibrationLines: [String] {
    guard isCalibrationRead else { return [] }
    var lines = ["", "OBD calibration IDs and verification numbers · Mode 09 · " + calibrationRoute, CalibrationSource.scope]
    if calibrations.isEmpty { lines.append(CalibrationSource.incomplete) }
    for row in calibrations {
      lines.append("\(row.source) · Support mask \(row.mask)")
      lines += row.calibrationPairs.map { "CALID  \($0.id) · CVN  \($0.cvn)" }
      lines += row.unpairedLines
    }
    return lines
  }

  var partLines: [String] {
    guard !moduleParts.isEmpty else { return [] }
    var lines = ["", "ECU part candidates · compatibility unverified"]
    for part in moduleParts {
      let stamp = String(format: "%.6f s", part.time)
      let value = part.value ?? "Undecoded"
      let warning = part.conflict ? " · Conflicting responses" : ""
      lines.append(
        "\(stamp)  \(part.source)  \(part.identifier)  \(part.role)  \(value)\(warning)  \(part.hex)")
    }
    return lines
  }

  var calendarLines: [String] {
    var lines = events.filter { $0.hasPrefix("Calendar candidate") }
    if let dashboardEvidence {
      lines += ["Dashboard · \(dashboardEvidence.frames) frames · \(dashboardEvidence.markers) marks"]
      lines += dashboardEvidence.lines
    }
    if !clockInputs.isEmpty {
      lines += ["I-bus time inputs · \(clockInputs.count) of \(clockInputCount) candidates", ClockInput.caution]
      for input in clockInputs { lines += [input.timing + " · Entry " + input.entry, input.displays] }
    }
    for step in calendarSteps {
      lines.append(
        "Possible time jump · \(step.source) · \(step.before) → \(step.after) · \(step.shiftLabel) beyond elapsed time"
      )
      lines += [step.timing, step.frameSummary]
    }
    if !calendarSteps.isEmpty { lines.append(CalendarStep.caution) }
    if !exchanges.isEmpty {
      lines += ["Recorded exchanges · \(exchanges.count) of \(exchangeCount) candidates", ObservedExchange.caution]
      lines += exchanges.map(\.evidence)
    }
    return lines
  }
}

extension Session {
  var vehicleMatches: Bool {
    guard let p = sourceIndex.identity else { return false }
    return p.year == profile.year && p.engine == profile.engine
  }
  var eligibleReferences: Bool {
    vehicleMatches && breakpointNote(year: profile.year).isEmpty && profile.year >= 2004
      && (capture?.scanOutcome?.operation != "address" || capture?.addressResults.isEmpty == false)
  }
  var mediaNote: String? {
    guard capture?.scanOutcome?.operation == "media" else { return nil }
    return "Media scan · MS-CAN via ACM · Optical ring status unknown"
  }
  var recordedRoutes: [CandidateRoute] {
    guard let p = sourceIndex.identity else { return [] }
    return capture?.scanOutcome?.operation == "media"
      ? mediaRoutes(year: p.year) : surveyRoutes(year: p.year)
  }
  var diagnosticReport: String {
    guard let a = capture else { return "" }
    let index = sourceIndex
    var lines = [
      "RR Diagnostics   /   L322", "Recorded session · " + fileName, "Selected profile · " + title,
      "Input · " + (raw ? "Raw CAN" : "Responses"),
      "VINs · " + (a.vins.isEmpty ? "Unknown" : a.vins.joined(separator: ", ")),
      "Packets \(a.packets.count) · Sources \(counts.count)" + (a.bodyMemory == nil && !a.isReadinessRead ? " · Fault records \(a.faults.count)" : ""),
      "Counts reflect only recorded traffic. Missing replies cannot establish vehicle health or fitted equipment.",
    ]
    if a.scanOutcome?.operation == "vin29" {
      lines += ["29-bit OBD VIN · Mode 09", a.vinSearch?.reason ?? "VIN unconfirmed",
        "Compare the full VIN with the vehicle. This read does not check fault memory."]
    }
    if let mediaNote { lines.append(mediaNote) }
    if let fault29Coverage { lines += ["", Self.fault29Scope, fault29Coverage] }
    if let summary = a.addressSummary {
      lines += ["", summary, "Route names are candidates. A VIN from another address cannot identify this module."]
      lines += a.addressResults.map(\.evidence)
    }
    if let memory = a.bodyMemory { lines += [""] + memory.reportLines }
    lines += a.calendarLines
    if raw, !a.configurationBroadcasts.isEmpty {
      lines.append(ConfigurationBroadcast.caution)
      for block in a.configurationBroadcasts {
        lines += ["\(block.source) · \(block.kind) · \(block.vehicle)", block.coverage, block.detail]
        lines += block.excluded
      }
    }
    lines += a.events.filter { $0.hasPrefix("AHCM candidate") }
    for heater in a.heaterTraces {
      lines.append(
        "Heater candidate · 2010 reference · \(heater.source) · \(heater.paired) matched pairs · status bits disagree in \(heater.conflicts) of \(heater.statusCount) replies · operation unknown"
      )
    }
    if let status = a.clipStatus {
      lines.append(
        "CAN clip · " + status + " · host elapsed seconds · timing alone cannot show cause")
      for m in a.markers {
        lines.append(
          String(
            format: "Event %u · %.6f s · %u of %u sources changed stable bits", m.number, m.time,
            m.changed, m.compared))
        lines += m.differences
      }
    }
    if !index.warnings.isEmpty { lines.append(index.warnings.joined(separator: " · ")) }
    for id in index.ordered {
      lines += ["", id + "   " + (index.uds[id]?.evidence ?? index.result(id))]
      lines += index.reported(id)
      for i in index.groups[id] ?? [] {
        let f = a.faults[i]
        lines.append(String(format: "%.6f s  ", f.time) + f.code + "  " + f.statusText)
        if !f.statusFlags.isEmpty { lines.append(f.statusFlags.joined(separator: ", ")) }
      }
    }
    lines += a.readinessLines
    lines += a.calibrationLines
    lines += a.partLines
    lines += a.coverageLines
    lines += snapshotLines(a.freezeFrames)
    lines += a.extendedLines
    lines += a.obdFrameLines
    if let action = mode01Read {
      lines += ["", action == .telemetry29 ? "29-bit OBD telemetry · Mode 01" : "29-bit OBD emissions · Mode 01"]
      if completeMode01Read {
        lines.append("\(a.samples.count) readings · Support masks rechecked · Each address reported separately")
        if a.samples.contains(where: { $0.signal.hasPrefix("MAP ") || $0.signal.hasPrefix("MAF ") }) {
          lines.append("MAP (4F) and MAF (50) use rechecked scales per source when supplied. Zero or unsupported settings use the default scale.")
        }
      } else {
        lines.append("Read incomplete or unverified. Review the adapter output before using these readings.")
      }
    }
    if a.scanOutcome?.operation == "monitor" {
      lines += ["", "OBD telemetry · Mode 01"]
      if a.telemetrySources.isEmpty {
        lines.append("Polling skipped, incomplete or unverified. Check the adapter output.")
      }
      for source in a.telemetrySources {
        let pids = source.advertisedPids.joined(separator: ", ")
        lines.append("\(source.source) · Support mask \(source.mask) · Selected PIDs " + (pids.isEmpty ? "none" : pids))
        if let mask = source.mask20 { lines.append("Mask 20 · " + mask) }
        if let mask = source.mask40 { lines.append("Mask 40 · " + mask) }
        if let value = source.scale4f { lines.append("MAP scale 4F · " + value + " · rechecked") }
        if let value = source.scale50 { lines.append("MAF scale 50 · " + value + " · rechecked") }
        lines.append("\(source.requested) requested · \(source.answered) answered · \(source.missing) missing")
      }
    }
    let missing = recordedRoutes.filter { index.uds[$0.source] == nil }
    if !missing.isEmpty && a.addressResults.isEmpty {
      lines +=
        ["", "Candidate routes without matching UDS evidence"]
        + missing.map { $0.module + "   " + $0.source }
    }
    for series in SignalSeries.group(a.samples) {
      lines.append(series.label + "   " + series.range)
      if let history = StateHistory(series.values) { lines += history.report }
    }
    if !sessionJournal.isEmpty { lines += ["", "Adapter output", sessionJournal] }
    return lines.joined(separator: "\n")
  }
  func inspect(_ source: String) {
    selectedSource = source
    page = .explore
  }
  func showFields(_ source: String) {
    selectedSource = source
    libraryTab = .measurements
    measureRecorded = true
    page = .library
  }
  func reference(_ f: Fault, tests: Bool) {
    query = f.code
    libraryTab = tests ? .pinpoints : .faults
    page = .library
  }
}

private struct SessionBar: View {
  @ObservedObject var s: Session
  var body: some View {
    VStack(alignment: .leading, spacing: 9) {
      HStack(spacing: 10) {
        if let a = s.capture {
          if s.savedAutomatically, let url = s.captureURL {
            Button("Saved on this Mac") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
              .help("Show recording in Finder")
          } else {
            Text(s.fileName).font(.headline).lineLimit(1).truncationMode(.middle)
          }
          Text(s.raw ? "RAW CAN" : "RESPONSES").tagText()
          Spacer()
          if s.unsavedLog != nil { Button("Save log…") { s.saveLog() } }
          Button("Report…") { s.save(s.diagnosticReport, "RR-Diagnostics.txt") }.disabled(
            a.packets.isEmpty && s.sessionJournal.isEmpty)
          if s.personalProfile && s.car.enabled && s.unsavedLog == nil && s.request == nil {
            if s.captureRevision == s.car.revision {
              Button("Scan again") { s.retryCar() }.disabled(s.powerPending)
            } else {
              Button("Back to live") { s.backToLive() }.disabled(s.powerPending)
            }
          }
          Button("Session") { s.page = .reader }
        } else {
          Button("Open responses…") { s.open() }
          Button("Open raw CAN…") { s.open(rawMode: true) }
          Spacer()
          if s.personalProfile && s.recordingDirectory != nil && !s.car.enabled {
            Button("Enable automatic connection") { s.toggleAutomatic(true) }
          }
          Button("USB devices") { s.page = .adapter }
        }
      }.disabled(s.busy)
      if let warning = s.captureWarning {
        Text(warning).font(.headline).foregroundStyle(amber)
      }
      if let p = s.sourceIndex.identity, !s.vehicleMatches {
        HStack {
          Text("VIN suggests \(String(p.year)) · \(p.engine)").foregroundStyle(amber)
          Button("Use profile") { s.choose(p) }.disabled(s.adapterActive)
        }
      }
      if !s.sourceIndex.warnings.isEmpty {
        Text(s.sourceIndex.warnings.joined(separator: "  ·  ")).foregroundStyle(amber)
      }
    }
  }
}

private struct SourceButton: View {
  let title: String
  let subtitle: String
  let badge: String
  let selected: Bool
  let warning: Bool
  let tap: () -> Void
  var body: some View {
    Button(action: tap) {
      VStack(alignment: .leading, spacing: 6) {
        Text(title).font(.headline).multilineTextAlignment(.leading).fixedSize(
          horizontal: false, vertical: true)
        HStack(spacing: 5) {
          Text(subtitle).lineLimit(1).truncationMode(.middle)
          Spacer(minLength: 2)
          Text(badge).foregroundStyle(warning ? amber : selected ? mint : .secondary).lineLimit(1)
        }.font(.caption.monospaced()).foregroundStyle(.secondary)
      }.padding(12).frame(maxWidth: .infinity, alignment: .leading)
        .background(selected ? mint.opacity(0.13) : panel, in: RoundedRectangle(cornerRadius: 10))
        .overlay(alignment: .leading) {
          if selected { Capsule().fill(mint).frame(width: 3).padding(.vertical, 12) }
        }
        .contentShape(Rectangle())
    }.buttonStyle(.plain)
  }
}

private struct EmptyCapture: View {
  let icon: String
  let title: String
  let detail: String
  var body: some View {
    VStack(spacing: 13) {
      Image(systemName: icon).font(.system(size: 34)).foregroundStyle(mint)
      Text(title).font(.title2.bold())
      Text(detail).multilineTextAlignment(.center).foregroundStyle(.secondary).fixedSize(
        horizontal: false, vertical: true
      ).frame(maxWidth: 385)
    }.frame(maxWidth: .infinity, maxHeight: .infinity)
  }
}

private struct ModulePartCard: View {
  let parts: [ModulePart]
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Text("ECU part numbers").font(.headline)
        Spacer()
        Text("Candidates").tagText()
      }
      ForEach(parts.prefix(20).indices, id: \.self) { i in
        let part = parts[i]
        DisclosureGroup {
          Text(String(format: "%.6f s", part.time) + " · " + part.hex)
            .font(.callout.monospaced()).textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
        } label: {
          HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(part.identifier).font(.callout.monospaced()).foregroundStyle(.secondary)
            Text(part.role).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Text(part.value ?? "Undecoded").font(.body.monospaced())
              .foregroundStyle(part.conflict || part.value == nil ? amber : mint)
              .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
          }
        }
      }
      if parts.contains(where: { $0.conflict }) {
        Text("Conflicting responses. Check the original bytes and source.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      if parts.count > 20 {
        Text("Showing 20 of \(parts.count) replies. The report includes all bytes.")
          .foregroundStyle(.secondary)
      }
      Text("Part numbers alone cannot confirm compatibility.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }.card()
  }
}

struct SystemsView: View {
  @ObservedObject var s: Session
  let openAdapter: (AdapterAction) -> Void
  @State private var search = ""
  var body: some View {
    if s.automaticHome {
      ConnectionHome(s: s)
    } else {
      results
    }
  }
  private var results: some View {
    VStack(alignment: .leading, spacing: 14) {
      SessionBar(s: s)
      if let a = s.capture, a.isReadinessRead {
        ScrollView { ReadinessEvidence(analysis: a) }
      } else if let memory = s.capture?.bodyMemory {
        ScrollView {
          VStack(alignment: .leading, spacing: 12) {
            BodyEvidence(s: s, memory: memory)
            Button("Inspect packets") { s.inspect(memory.source) }
          }
        }
      } else if let a = s.capture, !a.packets.isEmpty {
        let index = s.sourceIndex
        let routes = s.recordedRoutes
        let absent = routes.filter { index.uds[$0.source] == nil }
        if let summary = a.addressSummary {
          Text(summary).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        }
        if let note = s.mediaNote {
          Text(note).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        HStack(spacing: 10) {
          statistic("Sources", s.counts.count)
          statistic("Fault records", a.faults.count)
          statistic("UDS fault replies", a.udsSources.reduce(0) { $0 + Int($1.faultReplyCount) })
          if !a.addressResults.isEmpty {
            statistic("VIN matches", a.addressResults.filter { !$0.noLocalVIN }.count)
          } else if !a.obdFrames.isEmpty {
            statistic("OBD frames", a.obdFrames.count)
          } else {
            statistic("Readings", a.samples.count)
          }
        }
        HStack {
          TextField("Source, module or part number", text: $search).textFieldStyle(.roundedBorder)
          if !routes.isEmpty {
            Picker("Routes", selection: $s.showRouteCoverage) {
              Text("Recorded").tag(false)
              if !a.addressResults.isEmpty {
                Text("All addresses (\(a.addressResults.count))").tag(true)
              } else {
                Text("No UDS evidence (\(absent.count))").tag(true)
              }
            }.labelsHidden().pickerStyle(.segmented).fixedSize()
          }
        }
        if s.showRouteCoverage && !a.addressResults.isEmpty {
          addressTable(a.addressResults)
        } else if s.showRouteCoverage && !routes.isEmpty {
          ScrollView {
            VStack(alignment: .leading, spacing: 10) {
              Text(
                "Candidate addresses without a matching UDS reply. Equipment, scan attempts and health remain unknown."
              ).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
              ForEach(
                absent.filter {
                  matches([$0.module, $0.source, SourceIndex.names[$0.module] ?? ""])
                }, id: \.source
              ) { r in
                HStack {
                  Text(r.module).font(.body.monospaced().bold()).frame(
                    width: 74, alignment: .leading)
                  Text(SourceIndex.names[r.module] ?? "Candidate route")
                  Spacer()
                  Text(r.source).font(.body.monospaced()).foregroundStyle(.secondary)
                }.padding(.vertical, 6)
                Divider()
              }
            }.card()
          }
        } else {
          let ids = index.ordered.filter {
            matches([$0, index.title($0), index.uds[$0]?.moduleCandidate ?? ""])
              || index.parts[$0]?.contains(where: { part in
                matches([part.identifier, part.role, part.value ?? ""])
              }) == true
          }
          let current = ids.first(where: { $0 == s.focusSystem }) ?? ids.first
          if let current {
            HStack(alignment: .top, spacing: 16) {
              ScrollView {
                LazyVStack(spacing: 5) {
                  ForEach(ids, id: \.self) { source in
                    let row = index.uds[source]
                    SourceButton(
                      title: index.title(source),
                      subtitle: row?.moduleCandidate.map {
                        $0 + " · " + source.components(separatedBy: " ").first!
                      } ?? (row == nil ? "Source" : "UDS"),
                      badge: index.result(source), selected: current == source,
                      warning: index.groups[source] != nil || row?.lastNegative != nil
                        || index.parts[source]?.contains(where: { $0.conflict }) == true
                    ) { s.focusSystem = source }
                  }
                }
              }.frame(minWidth: 211, idealWidth: 256, maxWidth: 305)
              ScrollView { detail(current, a) }.frame(maxWidth: .infinity).id(current)
            }
          } else {
            Text("No matching source.").foregroundStyle(.secondary)
          }
        }
      } else {
        start
      }
    }.onChange(of: s.captureRevision) { _, _ in
      search = ""
    }
  }
  private func addressTable(_ rows: [AddressResult]) -> some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 12) {
        Text("Names are route candidates. A VIN at another address cannot identify a module.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 9) {
          GridRow {
            Text("Address")
            Text("Candidate")
            Text("VIN check")
            Text("Fault read")
          }.font(.headline)
          ForEach(rows.filter { matches([$0.evidence, SourceIndex.names[$0.module] ?? ""]) }, id: \.source) { r in
            GridRow {
              Text(r.source).font(.body.monospaced())
              Text(r.module).bold()
              Text(r.vinLabel).foregroundStyle(r.noLocalVIN ? Color.secondary : mint)
              Text(r.faultLabel).foregroundStyle((r.records ?? 0) > 0 ? amber : Color.primary)
            }
          }
        }.textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
      }.card()
    }
  }
  private func matches(_ terms: [String]) -> Bool {
    search.isEmpty || terms.contains { $0.localizedCaseInsensitiveContains(search) }
  }
  private func statistic(_ label: String, _ n: Int) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      Text(label).font(.callout).foregroundStyle(.secondary)
      Text(String(n)).font(.title2.monospacedDigit().bold())
    }.card()
  }
  private var start: some View {
    let routes = surveyRoutes(year: s.profile.year)
    return ScrollView {
      VStack(alignment: .leading, spacing: 16) {
        VStack(alignment: .leading, spacing: 14) {
          HStack(spacing: 15) {
            Image(systemName: "car.side").font(.system(size: 34)).foregroundStyle(mint)
            VStack(alignment: .leading, spacing: 5) {
              Text("Range Rover L322").font(.title2.bold())
              Text(s.title).foregroundStyle(.secondary)
            }
            Spacer()
            Text(s.capture == nil ? "NO CAPTURE" : "NO VALID PACKETS").tagText(amber)
          }
          Divider()
          HStack {
            TextField("Enter a 17-character VIN", text: $s.vin).font(.body.monospaced())
              .textFieldStyle(.roundedBorder)
            if let p = identify(vin: s.vin) {
              Button("Use \(String(p.year)) · \(p.engine)") { s.choose(p) }.disabled(
                s.adapterActive)
            } else if !s.vin.isEmpty {
              Text("Check VIN").foregroundStyle(amber)
            }
            Menu("Find VIN…") {
              Button("Search both CAN buses…") { openAdapter(.identify) }
              Button("Read 29-bit OBD VIN…") { openAdapter(.vin29) }
            }.fixedSize().disabled(s.busy)
          }
          Text(s.profile.network).foregroundStyle(.secondary)
        }.card()
        VStack(alignment: .leading, spacing: 13) {
          HStack {
            Text("CAN survey").font(.title3.bold())
            Spacer()
            if !routes.isEmpty {
              Button("Scan by address…") { openAdapter(.address) }.disabled(s.busy)
              Button("Review scan…") { openAdapter(.survey) }.disabled(s.busy)
            }
          }
          if !routes.isEmpty {
            Text("Candidate routes for this profile. Installed modules are unknown.")
              .foregroundStyle(.secondary)
            ForEach(["hs0", "ms0"], id: \.self) { bus in
              let group = routes.filter { $0.source.hasPrefix(bus + " ") }
              HStack(spacing: 10) {
                Text(bus == "hs0" ? "HS-CAN" : "MS-CAN").font(.body.monospaced().bold()).frame(
                  width: 76, alignment: .leading)
                Text(group.map(\.module).joined(separator: "   ")).font(.callout.monospaced())
                  .fixedSize(horizontal: false, vertical: true)
                Spacer()
                Text(String(group.count)).tagText()
              }
            }
            Divider()
            Text("Isolated bench only. The survey excludes legacy serial and optical devices.")
              .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          } else {
            Text("No verified CAN survey plan for this year. Open recorded responses for analysis.")
              .foregroundStyle(amber)
          }
        }.card()
        if !mediaRoutes(year: s.profile.year).isEmpty {
          VStack(alignment: .leading, spacing: 10) {
            HStack {
              Text("Media modules").font(.title3.bold())
              Spacer()
              Button("Review media scan…") { openAdapter(.media) }.disabled(s.busy)
            }
            Text("Separate MS-CAN scan through the audio gateway. Optical ring status remains unknown.")
              .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          }.card()
        }
        Text(
          "Open a recording to see responses, fault status and measurements. A selected profile alone cannot identify the connected vehicle."
        ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }
    }
  }
  private func detail(_ id: String, _ a: Analysis) -> some View {
    let index = s.sourceIndex
    let row = index.uds[id]
    let faults = index.groups[id] ?? []
    return VStack(alignment: .leading, spacing: 12) {
      VStack(alignment: .leading, spacing: 12) {
        HStack {
          Text(index.title(id)).font(.title3.bold())
          Spacer()
          if let code = row?.moduleCandidate { Text(code + " candidate").tagText() }
        }
        if row?.moduleCandidate != nil {
          Text(id).font(.body.monospaced()).foregroundStyle(.secondary)
        }
        if let address = a.addressResults.first(where: { $0.source == id }) {
          if address.noLocalVIN {
            Text("\(address.module) route · \(address.vinLabel) · Module identity unknown")
              .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          }
          if address.records == nil { Text(address.faultLabel).foregroundStyle(.secondary) }
        }
        if let row {
          if row.vinReply, a.vins.count == 1 {
            Text(a.vins[0]).font(.body.monospaced()).textSelection(.enabled)
          }
          if let n = row.lastRecordCount {
            Text("Last fault reply · \(n) " + (n == 1 ? "record" : "records")).foregroundStyle(
              n == 0 ? mint : amber)
          } else if a.addressResults.isEmpty {
            Text("No decoded UDS fault reply").foregroundStyle(.secondary)
          }
          if let failure = row.lastNegative {
            Text("Last negative · " + failure).foregroundStyle(amber)
          }
        } else if let heater = a.heaterTraces.first(where: { $0.source == id }) {
          Text(
            "Auxiliary heater · 2010 CAN candidate · \(heater.paired) matched pairs · flame status unknown"
          ).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        } else if s.raw {
          Text("Raw traffic · no fault interpretation").foregroundStyle(amber)
        } else if id.hasPrefix("DS2 ") {
          Text("DS2 · module and fault format unverified.").foregroundStyle(amber)
        } else if id.hasPrefix("I-bus ") {
          Text("Passive recording · BMW framing. L322 compatibility unverified.").foregroundStyle(
            amber)
        } else {
          Text("Recorded source · module identity unknown").foregroundStyle(.secondary)
        }
        ForEach(index.reported(id), id: \.self) { line in
          Text(line).fixedSize(horizontal: false, vertical: true)
        }
        Divider()
        HStack {
          Button("Packets") { s.inspect(id) }
          if index.signals[id] != nil {
            Button("Telemetry") {
              s.focusMeasurement = id
              s.page = .signals
            }
          }
          if s.sdd?.hasMeasurements() == true { Button("SDD fields") { s.showFields(id) } }
        }
      }.card()
      if let parts = index.parts[id] { ModulePartCard(parts: parts) }
      ExtendedRecords(records: a.extendedHistory(source: id))
      SnapshotRecords(s: s, source: id)
      if let frames = index.obdFrames[id] {
        ObdRecords(s: s, frames: Array(frames.prefix(20)), showPackets: false)
        if frames.count > 20 {
          Text("Showing 20 of \(frames.count) OBD frames. Open Fault codes to see all frames.")
            .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
      }
      if !faults.isEmpty {
        VStack(alignment: .leading, spacing: 10) {
          HStack {
            Text("Fault records").font(.headline)
            Spacer()
            Button("Inspect faults") {
              s.focusFaultSource = id
              s.page = .faults
            }
          }
          ForEach(faults.prefix(5), id: \.self) { i in
            let f = a.faults[i]
            HStack {
              Text(f.code).tagText(amber)
              Text(f.statusText).font(.callout).foregroundStyle(.secondary)
            }
          }
          if faults.count > 5 { Text("+ \(faults.count-5) more records") }
        }.card()
      }
      Text(
        "Results apply to this recording only. An empty reply covers its request filter. No reply leaves the result unknown."
      ).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      if index.parts[id]?.contains(where: { $0.conflict }) != true {
        ModuleReadRequest(s: s, target: .archive(id))
      }
    }
  }
}

// Index lookups use the selected profile. From a capture, require an exact
// fault on the matching UDS source with that source's own VIN evidence.
struct WorkshopSelection: Identifiable {
  let id = UUID()
  let db: Sdd
  let definition: Definition
  let screens: [WorkshopScreen]
  let source: String?
  let year: UInt16
  let engine: String
  let revision: UUID

  var logger: Bool { screens.contains { $0.lines.contains(where: \.logger) } }

  @MainActor func current(in s: Session) -> Bool {
    s.sdd === db && s.profile.year == year && s.profile.engine == engine
      && s.captureRevision == revision
  }
}

extension Session {
  func workshopSelection(_ d: Definition, fault: Fault? = nil) -> WorkshopSelection? {
    guard let db = sdd, db.hasWorkshop() else { return nil }
    if let fault {
      guard eligibleReferences, !raw, fault.service == 0x59, fault.code == d.code,
        let row = sourceIndex.uds[fault.source], row.moduleCandidate == d.module, row.vinReply,
        row.faultReplyCount > 0, capture?.faults.contains(fault) == true
      else { return nil }
    }
    let screens = db.workshop(
      year: profile.year, engine: profile.engine, module: d.module, code: d.code
    ).filter {
      $0.group == d.group && $0.engine == d.engine && $0.module == d.module
        && $0.code == d.code && !$0.lines.isEmpty
    }
    guard !screens.isEmpty else { return nil }
    return WorkshopSelection(
      db: db, definition: d, screens: screens, source: fault?.source, year: profile.year,
      engine: profile.engine, revision: captureRevision)
  }
}

struct WorkshopLink: View {
  @ObservedObject var s: Session
  let definition: Definition
  var fault: Fault? = nil
  @State private var presented: WorkshopSelection?

  var body: some View {
    if let match = s.workshopSelection(definition, fault: fault) {
      HStack(spacing: 10) {
        Button {
          presented = match
        } label: {
          Label("Workshop checks…", systemImage: "book.pages")
        }
        if match.logger {
          Label("Data logger", systemImage: "waveform.path.ecg").font(.caption)
            .foregroundStyle(mint).help("The reference mentions a data logger. Signal availability is unknown.")
        }
      }.sheet(item: $presented) { WorkshopSheet(s: s, selection: $0) }
    }
  }
}

struct WorkshopSheet: View {
  @ObservedObject var s: Session
  let selection: WorkshopSelection
  @Environment(\.dismiss) private var dismiss

  var body: some View {
    let d = selection.definition
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Text(d.code).font(.system(.title2, design: .monospaced).bold())
        Text(d.module).tagText()
        Text("SDD 169 · Workshop checks").foregroundStyle(.secondary)
        Spacer()
        Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
      }
      if selection.current(in: s) {
        VStack(alignment: .leading, spacing: 6) {
          Text(d.description).font(.headline).fixedSize(horizontal: false, vertical: true)
          Text("\(selection.year) · \(selection.engine) · \(d.group) · "
            + (d.engine.isEmpty ? "No engine qualifier" : d.engine)
            + (selection.source.map { " · Candidate from " + $0 } ?? " · Manual lookup"))
            .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        VStack(alignment: .leading, spacing: 5) {
          let note = breakpointNote(year: selection.year)
          if !note.isEmpty { Text(note) }
          Text("Reference only. Verify fitment, conditions and safety steps in the workshop manual. This view cannot run procedures or confirm live signal support.")
        }.foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        ScrollView {
          VStack(alignment: .leading, spacing: 12) {
            ForEach(selection.screens.indices, id: \.self) { i in
              screen(selection.screens[i])
            }
          }.textSelection(.enabled).padding(.trailing, 7)
        }
      } else {
        Text("The profile, library or session changed. Reopen this reference from the current fault.")
          .foregroundStyle(amber)
        Spacer()
      }
    }.padding(22).frame(width: 710, height: 566)
      .background(base).environment(\.colorScheme, .dark)
  }

  private func screen(_ page: WorkshopScreen) -> some View {
    VStack(alignment: .leading, spacing: 9) {
      HStack {
        Text(page.link == "base" ? "Base code" : "Fault type").font(.headline)
        if page.link == "general fault type" {
          Text("No engine qualifier on this page").font(.callout).foregroundStyle(amber)
        }
        Spacer()
        Text("SDD " + page.screenId).tagText()
      }
      Divider()
      ForEach(page.lines.indices, id: \.self) { i in
        let line = page.lines[i]
        let heading = line.reference.hasPrefix("J_I_")
        let warning = ["WARN", "CAUTION", "NOTE"].contains { line.reference.contains($0) }
        VStack(alignment: .leading, spacing: 4) {
          if line.logger {
            Label("Data logger", systemImage: "waveform.path.ecg").font(.caption.bold())
              .foregroundStyle(mint)
          }
          Text(verbatim: line.text).font(heading ? .headline : .body)
            .foregroundStyle(warning ? amber : Color.primary)
            .fixedSize(horizontal: false, vertical: true)
        }.padding(.leading, line.reference.contains("_CHILD_") ? 18 : 0)
          .padding(.top, heading && i > 0 ? 6 : 0)
          .help(line.reference)
      }
    }.card()
  }
}

struct Fault29Evidence: View {
  let coverage: String
  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      Text(Session.fault29Scope).font(.headline)
      Text(verbatim: coverage).font(.system(.callout, design: .monospaced))
        .foregroundStyle(coverage == Session.fault29Incomplete ? amber : Color.primary)
        .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
    }.frame(maxWidth: .infinity, alignment: .leading).card()
  }
}

struct FaultsView: View {
  @ObservedObject var s: Session
  @State private var search = ""
  @State private var selected: Int?
  @State private var showObd = false
  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      SessionBar(s: s)
      if let coverage = s.fault29Coverage { Fault29Evidence(coverage: coverage) }
      if let a = s.capture, !a.faults.isEmpty && !a.obdFrames.isEmpty {
        Picker("Fault evidence", selection: $showObd) {
          Text("Fault records (\(a.faults.count))").tag(false)
          Text("OBD freeze frames (\(a.obdFrames.count))").tag(true)
        }.labelsHidden().pickerStyle(.segmented).fixedSize()
      }
      if let a = s.capture, a.isReadinessRead {
        ScrollView { ReadinessEvidence(analysis: a) }
      } else if let memory = s.capture?.bodyMemory {
        ScrollView { BodyEvidence(s: s, memory: memory) }
      } else if let a = s.capture, !a.obdFrames.isEmpty && (showObd || a.faults.isEmpty) {
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 12) {
            ObdRecords(s: s, frames: a.obdFrames)
          }
        }
      } else if let a = s.capture, !a.faults.isEmpty {
        let ids = a.faults.indices.filter { i in
          let f = a.faults[i]
          return (s.focusFaultSource == nil || f.source == s.focusFaultSource)
            && (search.isEmpty
              || [f.code, f.source, f.category, s.sourceIndex.title(f.source)].contains {
                $0.localizedCaseInsensitiveContains(search)
              })
        }
        let current = ids.first { $0 == selected }
          ?? ids.first { a.faults[$0].code == s.focusSnapshotCode } ?? ids.first
        HStack {
          TextField("Code, source, system or category", text: $search).textFieldStyle(
            .roundedBorder)
          Picker("Source", selection: $s.focusFaultSource) {
            Text("All sources").tag(String?.none)
            ForEach(s.sourceIndex.groups.keys.sorted(), id: \.self) { Text($0).tag(Optional($0)) }
          }.labelsHidden().frame(width: 174)
          Text(ids.count == 1 ? "1 record" : "\(ids.count) records").tagText(amber)
        }
        if let current {
          HStack(alignment: .top, spacing: 16) {
            ScrollView {
              LazyVStack(spacing: 6) {
                ForEach(ids, id: \.self) { i in
                  let f = a.faults[i]
                  SourceButton(
                    title: f.listTitle, subtitle: f.source, badge: String(format: "%.3f s", f.time),
                    selected: current == i, warning: false
                  ) { selected = i }
                }
              }
            }.frame(minWidth: 215, idealWidth: 248, maxWidth: 290)
            ScrollView { detail(a.faults[current]) }.id(current).frame(maxWidth: .infinity)
          }
        } else {
          Text("No matching records.").foregroundStyle(.secondary)
        }
      } else {
        EmptyCapture(
          icon: "doc.text.magnifyingglass",
          title: s.capture == nil ? "No session open" : "No decoded fault records",
          detail: s.raw
            ? "Raw CAN preserves frame bytes. Open a diagnostic response log to interpret fault codes."
            : "Only recorded fault responses can be evaluated. Missing records leave the vehicle condition unknown."
        )
      }
    }.onChange(of: s.captureRevision) { _, _ in
      search = ""
      selected = nil
      showObd = false
    }
  }
  private func detail(_ f: Fault) -> some View {
    let source = s.sourceIndex.title(f.source)
    return VStack(alignment: .leading, spacing: 12) {
      VStack(alignment: .leading, spacing: 10) {
        HStack {
          Text(f.code).font(.system(.title, design: .monospaced).bold()).foregroundStyle(amber)
          Spacer()
          Text(String(format: "%.6f s", f.time)).font(.callout.monospaced()).foregroundStyle(
            .secondary)
        }
        Text(source == f.source ? f.source : source + " candidate  ·  " + f.source).font(.headline)
        Text(f.statusText).font(.callout.monospaced()).foregroundStyle(.secondary)
        if let status = f.status, let mask = f.availability, f.service == 0x59 {
          Divider()
          if f.statusFlags.isEmpty {
            Text("No supported status flags set").foregroundStyle(.secondary)
          }
          ForEach(f.statusFlags, id: \.self) { label in
            Label(label, systemImage: "circle.fill").font(.callout).foregroundStyle(amber)
          }
          if (status & ~mask) != 0 {
            Text("Status contains bits outside this reply’s mask. Check the original packet.")
              .foregroundStyle(amber)
          }
        }
        HStack {
          Button("Packets") { s.inspect(f.source) }
          Button("Code index") { s.reference(f, tests: false) }
          if s.sdd?.hasGuidance() == true {
            Button("Test references") { s.reference(f, tests: true) }
          }
        }
      }.textSelection(.enabled).card()
      if f.service == 0x59 {
        ExtendedRecords(records: s.capture?.extendedHistory(source: f.source, code: f.code) ?? [])
        SnapshotRecords(s: s, source: f.source, code: f.code)
        ModuleReadRequest(s: s, target: .snapshot(f))
      }
      references(f)
    }
  }
  @ViewBuilder private func references(_ f: Fault) -> some View {
    if f.service == 0x59 && s.sourceIndex.uds[f.source]?.vinReply != true {
      Text("No VIN from this address. Module identity and automatic fault references are unavailable.")
        .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
    } else if !s.eligibleReferences {
      Text(
        "Automatic definitions require one matching VIN and an unambiguous model year. Manual lookup uses the selected profile."
      ).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
    } else {
      let module = s.sourceIndex.uds[f.source]?.moduleCandidate
      let entries =
        s.sdd?.search(year: s.profile.year, engine: s.profile.engine, query: f.code).filter {
          $0.code == f.code && $0.module == module
        } ?? []
      if !entries.isEmpty {
        ForEach(entries.indices, id: \.self) { i in
          let d = entries[i]
          VStack(alignment: .leading, spacing: 10) {
            Text("SDD candidate · " + d.group + " · " + d.module).font(.headline).foregroundStyle(
              mint)
            Text(d.description).fixedSize(horizontal: false, vertical: true)
            WorkshopLink(s: s, definition: d, fault: f)
            if !d.possibleCauses.isEmpty {
              Divider()
              Text("Possible causes").font(.headline)
              ForEach(d.possibleCauses.indices, id: \.self) { j in
                Text("•  " + d.possibleCauses[j]).foregroundStyle(.secondary).fixedSize(
                  horizontal: false, vertical: true)
              }
            }
          }.textSelection(.enabled).card()
        }
      } else {
        VStack(alignment: .leading, spacing: 10) {
          Text("Reference check").font(.headline)
          if module == "PCM" && s.profile.engine == "3.6 TDV8",
            let line = lookup(query: f.code).first(where: { $0.hasPrefix(f.code + " ") })
          {
            Text(line).fixedSize(horizontal: false, vertical: true)
          }
          Text(
            s.sdd == nil
              ? "Import SDD 169 in Code index for module-specific definitions."
              : "No exact code and candidate module match. Check the source, subtype and equipment."
          ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }.card()
      }
    }
  }
}

// A code can change while its SDD label stays the same. Preserve both, and
// never carry a label into a later sample outside its declared range.
struct StateHistory {
  let observations: [Reading]
  var latest: String { observations.last!.state ?? "Unlabelled" }
  var changes: Int { observations.count - 1 }
  var summary: String { changes == 1 ? "1 change" : "\(changes) changes" }

  init?(_ readings: [Reading]) {
    guard readings.contains(where: { $0.state != nil }) else { return nil }
    var rows = [Reading]()
    for sample in readings {
      if let previous = rows.last, previous.value == sample.value, previous.state == sample.state {
        continue
      }
      rows.append(sample)
    }
    observations = rows
  }

  var report: [String] {
    ["SDD states · " + summary + " · adapter receipt times"] + observations.map { reading in
      String(format: "%.6f s · %.7g · ", reading.time, reading.value) + (reading.state ?? "Unlabelled")
    }
  }
}

struct StateSummary: View {
  let history: StateHistory
  var body: some View {
    HStack(alignment: .firstTextBaseline, spacing: 10) {
      Text(history.latest).font(.headline).fixedSize(horizontal: false, vertical: true)
      Spacer(minLength: 4)
      Text(history.summary).font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize()
    }
  }
}

// Retain each existing numeric CSV schema unless the series contains a label.
enum ReadingCSV {
  static func quote(_ text: String) -> String {
    "\"" + text.replacingOccurrences(of: "\"", with: "\"\"") + "\""
  }
  static func export<T>(_ data: [T], header: String, state: KeyPath<T, String?>, row: (T) -> String) -> String {
    let labels = data.contains { $0[keyPath: state] != nil }
    let rows = data.map { sample in
      row(sample) + (labels ? "," + quote(sample[keyPath: state] ?? "") : "")
    }
    return ([header + (labels ? ",state" : "")] + rows).joined(separator: "\n")
  }
}

struct SignalSeries: Identifiable {
  let source: String
  let signal: String
  let values: [Reading]
  var id: String { source + " / " + signal }
  var label: String { source + "   " + signal }
  var minimum: Double { values.map(\.value).min()! }
  var maximum: Double { values.map(\.value).max()! }
  var range: String {
    if values.count == 1 { return String(format: "%.6g · 1 sample", minimum) }
    return String(format: "%.5g … %.5g · %d samples", minimum, maximum, values.count)
  }
  var csv: String { Self.csv(values) }
  static func csv(_ readings: [Reading]) -> String {
    ReadingCSV.export(readings, header: "time_seconds,source,signal,value", state: \.state) { r in
      "\(r.time),\(ReadingCSV.quote(r.source)),\(ReadingCSV.quote(r.signal)),\(r.value)"
    }
  }
  static func group(_ samples: [Reading]) -> [SignalSeries] {
    Dictionary(grouping: samples, by: { $0.source + " / " + $0.signal }).values.map {
      SignalSeries(source: $0[0].source, signal: $0[0].signal, values: $0)
    }.sorted { $0.id < $1.id }
  }
}

struct MonitorReadings: View {
  let options: [MonitorOption]
  var remove: ((UInt32) -> Void)? = nil

  var body: some View {
    VStack(alignment: .leading, spacing: 5) {
      ForEach(options, id: \.key) { choice in
        HStack {
          Text(choice.identifier).tagText()
          Text(choice.title).lineLimit(1).help(choice.title)
          Spacer()
          if let remove {
            Button { remove(choice.key) } label: {
              Image(systemName: "xmark.circle").frame(width: 24, height: 22)
                .contentShape(Rectangle())
            }.buttonStyle(.plain).foregroundStyle(.secondary)
              .accessibilityLabel("Remove " + choice.title).help("Remove " + choice.identifier)
          }
        }
      }
      if options.count > 1 {
        Text("Read in sequence. Each reply has its own timestamp.")
          .font(.caption).foregroundStyle(.secondary)
      }
    }
  }
}

struct MeasurementConfirmation: View {
  @ObservedObject var s: Session
  let review: MeasurementReview
  @Environment(\.dismiss) private var dismiss

  var body: some View {
    let valid = s.stillCurrent(review)
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Text("Review SDD recording").font(.title2.bold())
        Spacer()
        if let code = review.code { Text(code).tagText(amber) }
      }
      if review.code != nil {
        Text("Check the code with your AI client. Sharing requires a second approval.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      ScrollView {
        Text(review.warning).frame(maxWidth: .infinity, alignment: .leading)
          .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
      }.card()
      if !valid {
        Text("The setup or request changed. Close this review and check the selection again.")
          .foregroundStyle(amber)
      }
      HStack {
        Spacer()
        Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
        Button("Run on test bus") {
          dismiss()
          s.runAdapter(
            .monitor, route: .hs11, serial: review.serial, requestID: review.requestID,
            measurement: review)
        }.disabled(!valid)
      }
    }.padding(22).frame(width: 570, height: 432)
      .background(base).environment(\.colorScheme, .dark)
  }
}

private struct MonitorPanel: View {
  @ObservedObject var s: Session
  @State private var obdReview: AdapterReview?
  @State private var review: MeasurementReview?

  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      if s.activeMonitor != nil {
        HStack {
          ProgressView().controlSize(.small)
          Text(s.activeMeasurement?.label ?? (s.monitorMode.rawValue + " recording"))
            .font(.headline)
          Text("\(s.pendingReadings.count) samples").foregroundStyle(.secondary)
          Spacer()
          Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopMonitor() }
            .disabled(s.stopping)
        }
        if let m = s.activeMeasurement {
          HStack {
            Text(m.option.source).tagText()
            Text(m.options.count == 1 ? m.option.title : "Read in sequence · individual timestamps")
              .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          }
        }
      } else {
        HStack {
          Picker("Monitor", selection: $s.monitorMode) {
            ForEach(MonitorMode.allCases, id: \.self) { mode in Text(mode.rawValue).tag(mode) }
          }.labelsHidden().pickerStyle(.segmented).fixedSize()
          Spacer()
          Picker("Transport", selection: $s.transportSerial) {
            Text("Direct USB").tag(false)
            Text("USB serial").tag(true)
          }.labelsHidden().pickerStyle(.segmented).fixedSize()
          if s.useSddMonitor {
            Button("Review recording…") {
              review = s.measurementReview()
            }.disabled(s.measurementReview() == nil)
              .sheet(item: $review) { MeasurementConfirmation(s: s, review: $0) }
          } else {
            Button("Review recording…") { obdReview = s.obdRecordingReview }
              .disabled(s.obdRecordingReview == nil)
              .alert(item: $obdReview) { approved in
                Alert(
                  title: Text(approved.action.label + "?"),
                  message: Text(approved.warning),
                  primaryButton: .default(Text("Run on test bus")) {
                    guard s.obdRecordingReview == approved else {
                      s.notice = "The setup changed. Review the recording again."
                      return
                    }
                    s.runAdapter(approved.action, route: approved.route, serial: approved.serial)
                  }, secondaryButton: .cancel())
              }
          }
        }.disabled(s.busy)
        if s.useSddMonitor { choices.disabled(s.busy) }
      }
      Text(status).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
    }.card()
  }

  private var status: String {
    if s.activeMonitor == nil {
      if s.unsavedLog != nil { return "Save or discard this capture before recording again." }
      if s.useSddMonitor && s.monitorMismatch {
        return "The recorded VIN is ambiguous, unknown or conflicts with the selected profile."
      }
    }
    let manufacturer = s.activeMonitor == nil ? s.useSddMonitor : s.activeMeasurement != nil
    if !manufacturer && s.activeMonitor != nil {
      return "Isolated bench only · Readings are provisional until the recording passes its checks."
    }
    if !manufacturer && s.monitorMode == .obd29 {
      return "Isolated bench only · up to 42 requests · 60 s polling budget · hardware unverified"
    }
    return manufacturer
      ? "Isolated bench only · requires a matching VIN reply · hardware and routes unverified"
      : "Isolated bench only · up to 37 requests including scale checks · hardware unverified"
  }

  @ViewBuilder private var choices: some View {
    if s.importing {
      Text("Importing SDD measurements…").foregroundStyle(.secondary)
    } else if s.sdd?.hasMeasurements() != true {
      HStack {
        Text("Import the SDD 169 library to choose manufacturer measurements.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        Spacer()
        Button("Import library…") { s.selectInstaller() }
      }
    } else {
      let options = s.monitorOptions
      if options.isEmpty {
        Text("No SDD recording routes for this year and engine.").foregroundStyle(.secondary)
      } else {
        let groups = Dictionary(grouping: options, by: \.module)
        let selected = s.monitorKeys.compactMap { key in options.first { $0.key == key } }
        let current = selected.first
        HStack {
          Menu {
            ForEach(groups.keys.sorted(), id: \.self) { module in
              Menu(SourceIndex.names[module].map { module + " · " + $0 } ?? module) {
                ForEach(groups[module] ?? [], id: \.key) { option in
                  Button(option.identifier + " · " + option.title) { s.monitorKey = option.key }
                }
              }
            }
          } label: {
            Text(current.map { $0.module + " · Replace selection" }
              ?? "Choose module and measurement…").lineLimit(1)
          }
          if let current {
            let available = options.filter {
              $0.module == current.module && $0.source == current.source
                && !s.monitorKeys.contains($0.key)
            }
            Menu("Add reading") {
              ForEach(available, id: \.key) { option in
                Button(option.identifier + " · " + option.title) {
                  s.monitorKeys.append(option.key)
                }
              }
            }.disabled(available.isEmpty || selected.count >= 6).fixedSize()
            Text(current.source).tagText()
          }
        }
        if !selected.isEmpty {
          MonitorReadings(options: selected) { key in s.monitorKeys.removeAll { $0 == key } }
        }
      }
    }
  }
}

// Use the original response timestamps. A channel can start later or end
// earlier than another, and a single response may supply several fields.
struct ReadingWindow {
  let first: Double
  let duration: Double

  init?(_ readings: [Reading]) {
    guard let start = readings.first, let end = readings.last, end.time > start.time,
      readings.allSatisfy({ $0.source == start.source && $0.time.isFinite }),
      zip(readings, readings.dropFirst()).allSatisfy({ $0.time <= $1.time })
    else { return nil }
    first = start.time
    duration = end.time - start.time
  }
  func positions(_ line: SignalSeries) -> [Double] {
    line.values.map { ($0.time - first) / duration }
  }
}

private struct SequentialReadings: View {
  let channels: [SignalSeries]
  let window: ReadingWindow

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 10) {
        Text((channels.first?.source ?? "") + " · Elapsed time from first reply · independent value scales")
          .font(.caption).foregroundStyle(.secondary)
        ForEach(channels) { line in
          VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .top) {
              Text(line.signal).font(.headline).fixedSize(horizontal: false, vertical: true)
              Spacer()
              Text(line.range).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                .fixedSize()
            }
            let history = StateHistory(line.values)
            if let history { StateSummary(history: history) }
            Trace(samples: line.values.map(\.value), positions: window.positions(line), discrete: history != nil)
              .frame(height: 60)
            HStack {
              Text("0 s")
              Spacer()
              Text(String(format: "%.3f s", window.duration))
            }.overlay { Text(String(format: "%.3f s", window.duration / 2)) }
              .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
          }.card()
        }
      }
    }
  }
}

struct TelemetryView: View {
  @ObservedObject var s: Session
  @State private var selected: String?
  @State private var together = !(CommandLine.arguments.contains("--verify-package")
    && ProcessInfo.processInfo.environment["RR_MONITOR_SINGLE"] == "1")
  var isRecording: Bool { s.activeMonitor != nil }
  var body: some View {
    let readings = isRecording ? s.pendingReadings : s.capture?.samples ?? []
    let grouped = isRecording
      ? s.activeMeasurement != nil || s.monitorMode == .obd29
      : s.capture?.scanOutcome?.operation == "measurement" || s.capture?.scanOutcome?.operation == "telemetry29"
    let series = SignalSeries.group(readings)
    let window = grouped && series.count > 1 ? ReadingWindow(readings) : nil
    let visible = series.filter { s.focusMeasurement == nil || $0.source == s.focusMeasurement }
    let current = visible.first { $0.id == selected } ?? visible.first
    return VStack(alignment: .leading, spacing: 14) {
      if !isRecording { SessionBar(s: s) }
      MonitorPanel(s: s)
      if !isRecording && s.unverifiedMode01Read {
        Text("Incomplete or unverified OBD read. Check the adapter output before using these readings.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      if let current {
        HStack {
          Text(isRecording ? "Incoming readings" : "Recorded readings").font(.headline)
          Spacer()
          if s.focusMeasurement != nil { Button("All sources") { s.focusMeasurement = nil } }
          if window != nil {
            Picker("Channels", selection: $together) {
              Text("Together").tag(true)
              Text("Single").tag(false)
            }.labelsHidden().pickerStyle(.segmented).fixedSize()
          }
          if together && window != nil {
            Button("Export all…") { s.save(SignalSeries.csv(readings), "Telemetry.csv") }
          } else {
            Button("Export channel…") { s.save(current.csv, "Telemetry.csv") }
          }
        }
        if together, let window {
          SequentialReadings(channels: visible, window: window)
        } else {
          HStack(alignment: .top, spacing: 16) {
            ScrollView {
              LazyVStack(spacing: 6) {
                ForEach(visible) { line in
                  SourceButton(
                    title: line.signal, subtitle: line.source,
                    badge: String(format: "%.5g", line.values.last!.value),
                    selected: current.id == line.id, warning: false
                  ) { selected = line.id }.help(line.label)
                }
              }
            }.frame(minWidth: 207, idealWidth: 228, maxWidth: 265)
            ScrollView { channel(current) }.frame(maxWidth: .infinity).id(current.id)
          }
        }
      } else {
        EmptyCapture(
          icon: "waveform.path.ecg",
          title: isRecording ? "Waiting for a supported response"
            : s.useSddMonitor && !s.monitorKeys.isEmpty ? "Selected readings" : "No decoded readings",
          detail: emptyDetail
        )
        if !isRecording, s.sdd?.hasMeasurements() == true, !s.selectedSource.isEmpty {
          Button("Inspect manufacturer fields") { s.showFields(s.selectedSource) }
        }
      }
    }.onChange(of: s.captureRevision) { _, _ in selected = nil }
  }
  private var emptyDetail: String {
    if s.activeMeasurement != nil {
      return "The module must return a matching VIN before polling begins."
    }
    if isRecording {
      return "Only responses matching the advertised PID mask appear during recording."
    }
    if s.useSddMonitor {
      if !s.monitorKeys.isEmpty {
        return "Review the selected identifiers and transport before starting a bench recording."
      }
      return
        "Select up to six readings from one module. To inspect a response log, open the matching fields in Code index."
    }
    return
      "Open an OBD response log or review a bench recording. Choose SDD for manufacturer measurements."
  }
  private func channel(_ line: SignalSeries) -> some View {
    let last = line.values.last!
    return VStack(alignment: .leading, spacing: 12) {
      HStack {
        Text(line.signal).font(.headline)
        Spacer()
        Text(line.source).font(.callout.monospaced()).foregroundStyle(.secondary)
      }
      HStack(alignment: .firstTextBaseline) {
        Text(String(format: "%.6g", last.value)).font(
          .system(size: 32, weight: .semibold, design: .rounded)
        ).foregroundStyle(mint)
        Spacer()
        Text(String(format: "%.6f s", last.time)).font(.callout.monospaced())
      }
      let history = StateHistory(line.values)
      if let history { StateSummary(history: history) }
      if line.values.count > 1 {
        Trace(samples: line.values.suffix(3000).map(\.value), discrete: history != nil).frame(height: 106)
        Text(line.range).monospacedDigit()
        Text("Last \(min(3000,line.values.count)) samples in capture order").font(.caption)
          .foregroundStyle(.secondary)
      } else {
        Text("One recorded sample").font(.caption).foregroundStyle(.secondary)
      }
      if let history {
        Divider()
        Text("First sample and changes · adapter time").font(.caption).foregroundStyle(.secondary)
        ForEach(history.observations.indices, id: \.self) { i in
          let r = history.observations[i]
          HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(String(format: "%.6f s", r.time)).font(.caption.monospaced()).foregroundStyle(.secondary)
            Text(r.state ?? "Unlabelled").fixedSize(horizontal: false, vertical: true)
            Spacer()
            Text(String(format: "%.7g", r.value)).font(.callout.monospacedDigit())
          }
        }
      }
      if !isRecording { Button("Inspect packets") { s.inspect(line.source) } }
    }.card()
  }
}

// A comparison uses all sources in this snapshot. No adapter or MCP access.
struct EventReviewRow: Identifiable {
  let id = UUID()
  var seconds: String
  var value: String
  var control: Bool

  init(seconds: String = "", value: String = "", control: Bool? = nil) {
    self.seconds = seconds
    self.value = value
    self.control = control ?? value.isEmpty
  }
}

struct EventReviewForm {
  var rows = (0..<5).map { EventReviewRow(control: $0 == 0) } { didSet { result = nil } }
  var clock = true { didSet { result = nil } }
  var radius = "100" { didSet { result = nil } }
  var result: CanEventReview?

  var complete: Bool {
    rows.contains { $0.control } && rows.allSatisfy {
      !$0.seconds.isEmpty && ($0.control || !$0.value.isEmpty)
    }
  }

  func compare(_ analysis: Analysis) -> CanEventReview {
    let events = rows.map {
      // Only a checked control may be blank. Invalid input fails in the shared validator.
      CanEventObservation(
        seconds: Double($0.seconds) ?? -1, value: $0.control ? "" : ($0.value.isEmpty ? " " : $0.value))
    }
    return reviewCanEvents(
      analysis: analysis, observations: events, radiusMs: UInt16(radius) ?? 0, clock: clock)
  }
}

struct EventReviewButton: View {
  @ObservedObject var s: Session
  @State private var show = false

  var body: some View {
    Button("Compare events…") { show = true }
      .help("Find clock readings or driver display text across all raw CAN sources")
      .disabled(!s.raw || s.capture == nil || s.busy)
      .sheet(isPresented: $show) { EventReviewSheet(s: s) }
  }
}

struct EventReviewSheet: View {
  @ObservedObject var s: Session
  @Environment(\.dismiss) private var dismiss
  @State private var form: EventReviewForm
  @State private var revision: UUID
  @State private var working = false

  init(s: Session, form: EventReviewForm = EventReviewForm()) {
    self.s = s
    _revision = State(initialValue: s.captureRevision)
    _form = State(initialValue: form)
  }

  private var current: Bool { s.raw && revision == s.captureRevision && s.capture != nil }

  var body: some View {
    VStack(alignment: .leading, spacing: 15) {
      HStack {
        Text("Compare events").font(.title2.bold())
        Text("RAW CAN").tagText()
        Text(s.fileName).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
        Spacer()
        Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
      }
      if current {
        HStack {
          Picker("Observed value", selection: $form.clock) {
            Text("Clock").tag(true)
            Text("Driver display").tag(false)
          }.labelsHidden().pickerStyle(.segmented).frame(width: 235)
          Spacer()
          Text("Search radius")
          TextField("ms", text: $form.radius).frame(width: 58)
          Text("ms").foregroundStyle(.secondary)
        }.disabled(working)
        Text(form.clock
          ? "Enter the times you saw in HH:MM, using three different minute values. Repeat an earlier reading after a different one. Mark a window with none of those readings as a control."
          : "Enter three different labels you saw, then repeat one after a different label. Mark a window with none of those labels as a control. Use 3–32 printable ASCII characters.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        HStack(alignment: .top, spacing: 14) {
          observations.disabled(working)
          evidence
        }
        Text("Matches show timing and byte positions only. They cannot establish a control command. Never replay a match.")
          .foregroundStyle(amber).font(.callout).fixedSize(horizontal: false, vertical: true)
      } else {
        Text("The recording changed. Reopen this comparison for the current capture.")
          .foregroundStyle(amber)
        Spacer()
      }
    }.padding(22).frame(width: 772, height: 548)
      .background(base).environment(\.colorScheme, .dark)
  }

  private var observations: some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Text("Observations").font(.headline)
        Spacer()
        Text("\(form.rows.count) / 16").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
      }
      HStack {
        Text("Seconds").frame(width: 90, alignment: .leading)
        Text(form.clock ? "Time" : "Label")
        Spacer()
        Text("Control").padding(.trailing, 24)
      }.font(.caption).foregroundStyle(.secondary)
      ScrollView {
        VStack(spacing: 9) {
          ForEach($form.rows) { $row in
            HStack {
              TextField("Seconds", text: $row.seconds).frame(width: 90)
              if row.control {
                Text("Control").foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading)
              } else {
                TextField(form.clock ? "HH:MM" : "Label", text: $row.value)
              }
              Toggle("Control", isOn: $row.control).labelsHidden().toggleStyle(.checkbox).frame(width: 42)
              Button {
                let key = row.id
                form.rows.removeAll { $0.id == key }
              } label: { Image(systemName: "minus.circle") }
                .buttonStyle(.plain).disabled(form.rows.count <= 5).help("Remove observation")
            }
          }
        }.padding(.trailing, 6)
      }
      HStack {
        Button("Add row") { form.rows.append(EventReviewRow(control: false)) }
          .disabled(form.rows.count >= 16)
        Spacer()
        Button("Compare") { compare() }.buttonStyle(.borderedProminent)
          .disabled(!form.complete || s.busy)
      }
    }.card().frame(width: 350)
  }

  @ViewBuilder private var evidence: some View {
    VStack(alignment: .leading, spacing: 10) {
      Text("All sources").font(.headline)
      if working {
        ProgressView("Comparing events…").controlSize(.small)
      } else if let result = form.result {
        if let issue = result.issue {
          Text(issue).foregroundStyle(amber)
        } else {
          let hits = result.total == 1 ? "1 possible match" : "\(result.total) possible matches"
          Text("\(result.sourcesCompared) compared · " + hits).foregroundStyle(mint)
          if result.candidates.isEmpty {
            Text("No consistent match. Other encodings and routes remain possible.").foregroundStyle(.secondary)
          } else {
            ScrollView {
              VStack(alignment: .leading, spacing: 12) {
                ForEach(result.candidates.indices, id: \.self) { i in
                  candidate(result.candidates[i])
                }
                if result.total > result.limit { Text("First \(result.limit) matches shown.") }
              }.textSelection(.enabled).padding(.trailing, 7)
            }
          }
        }
      } else {
        Text("Use seconds from this recording. Keep the windows separate and choose a radius from 50 to 2,000 ms.")
        Text("Another CAN identifier on the same bus must stay active throughout the comparison.")
          .foregroundStyle(.secondary)
      }
      Spacer(minLength: 0)
    }.card()
  }

  private func candidate(_ hit: CanEventMatch) -> some View {
    VStack(alignment: .leading, spacing: 7) {
      Divider()
      HStack {
        Text(hit.source).font(.body.monospaced().bold())
        Spacer()
        Text("Byte \(hit.byteIndex)").tagText()
      }
      Text("\(hit.transport) · \(hit.format)").font(.callout)
      Text("Continuous source · \(hit.witness)").font(.callout).foregroundStyle(.secondary)
      HStack {
        Text("First match")
        Spacer()
        Text("Hits / messages")
      }.font(.caption).foregroundStyle(.secondary)
      ForEach(hit.windows.indices, id: \.self) { i in
        let w = hit.windows[i]
        HStack {
          Text("\(i + 1)").foregroundStyle(.secondary).frame(width: 18, alignment: .leading)
          Text(w.firstSeconds.map { String(format: "%.6f s", $0) } ?? "Control")
          Spacer()
          Text("\(w.matches) / \(w.messages)")
        }.font(.callout.monospaced())
      }
    }
  }

  private func compare() {
    guard !working, current, let capture = s.capture else { return }
    working = true
    let snapshot = form
    Task {
      let result = await Task.detached(priority: .userInitiated) { snapshot.compare(capture) }.value
      if current { form.result = result }
      working = false
    }
  }
}
