import SwiftUI

// A source is the exact interface and identifier in a capture. A route is only
// a candidate, even if an address and a VIN response coincide.
struct SourceIndex {
  var groups = [String: [Int]]()
  var parts = [String: [ModulePart]]()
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
          } else if text.hasPrefix("Pin 8 window") || text.hasPrefix("BMW display time candidate") {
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
  var category: String {
    switch service {
    case 0x43: return "OBD · Stored"
    case 0x47: return "OBD · Pending"
    case 0x4a: return "OBD · Permanent"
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

extension Analysis {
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
    for step in calendarSteps {
      lines.append(
        "Possible time jump · \(step.source) · \(step.before) → \(step.after) · \(step.shiftLabel) beyond elapsed time"
      )
      lines += [step.timing, step.frameSummary]
    }
    if !calendarSteps.isEmpty { lines.append(CalendarStep.caution) }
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
      "Packets \(a.packets.count) · Sources \(counts.count) · Fault records \(a.faults.count)",
      "Counts reflect only recorded traffic. Missing replies cannot establish vehicle health or fitted equipment.",
    ]
    if let mediaNote { lines.append(mediaNote) }
    lines += a.calendarLines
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
    lines += a.partLines
    lines += a.coverageLines
    lines += snapshotLines(a.freezeFrames)
    let missing = recordedRoutes.filter { index.uds[$0.source] == nil }
    if !missing.isEmpty {
      lines +=
        ["", "Candidate routes without matching UDS evidence"]
        + missing.map { $0.module + "   " + $0.source }
    }
    for series in SignalSeries.group(a.samples) {
      lines.append(series.label + "   " + series.range)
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
          Text(s.fileName).font(.headline).lineLimit(1).truncationMode(.middle)
          Text(s.raw ? "RAW CAN" : "RESPONSES").tagText()
          Spacer()
          if s.unsavedLog != nil { Button("Save log…") { s.saveLog() } }
          Button("Report…") { s.save(s.diagnosticReport, "RR-Diagnostics.txt") }.disabled(
            a.packets.isEmpty && s.sessionJournal.isEmpty)
          Button("Session") { s.page = .reader }
        } else {
          Button("Open responses…") { s.open() }
          Button("Open raw CAN…") { s.open(rawMode: true) }
          Spacer()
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
  @State private var missing = false
  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      SessionBar(s: s)
      if let a = s.capture, !a.packets.isEmpty {
        let index = s.sourceIndex
        let routes = s.recordedRoutes
        let absent = routes.filter { index.uds[$0.source] == nil }
        if let note = s.mediaNote {
          Text(note).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        HStack(spacing: 10) {
          statistic("Sources", s.counts.count)
          statistic("Fault records", a.faults.count)
          statistic("UDS fault replies", a.udsSources.reduce(0) { $0 + Int($1.faultReplyCount) })
          statistic("Readings", a.samples.count)
        }
        HStack {
          TextField("Source, module or part number", text: $search).textFieldStyle(.roundedBorder)
          if !routes.isEmpty {
            Picker("Routes", selection: $missing) {
              Text("Recorded").tag(false)
              Text("No UDS evidence (\(absent.count))").tag(true)
            }.labelsHidden().pickerStyle(.segmented).fixedSize()
          }
        }
        if missing && !routes.isEmpty {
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
      missing = false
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
            Button("Find VIN…") { openAdapter(.identify) }.disabled(s.busy)
          }
          Text(s.profile.network).foregroundStyle(.secondary)
        }.card()
        VStack(alignment: .leading, spacing: 13) {
          HStack {
            Text("CAN survey").font(.title3.bold())
            Spacer()
            if !routes.isEmpty { Button("Review scan…") { openAdapter(.survey) }.disabled(s.busy) }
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
        if let row {
          if row.vinReply, a.vins.count == 1 {
            Text(a.vins[0]).font(.body.monospaced()).textSelection(.enabled)
          }
          if let n = row.lastRecordCount {
            Text("Last fault reply · \(n) " + (n == 1 ? "record" : "records")).foregroundStyle(
              n == 0 ? mint : amber)
          } else {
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
      SnapshotRecords(s: s, source: id)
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

struct FaultsView: View {
  @ObservedObject var s: Session
  @State private var search = ""
  @State private var selected: Int?
  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      SessionBar(s: s)
      if let a = s.capture, !a.faults.isEmpty {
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
                    title: f.code, subtitle: f.source, badge: String(format: "%.3f s", f.time),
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
        SnapshotRecords(s: s, source: f.source, code: f.code)
        ModuleReadRequest(s: s, target: .snapshot(f))
      }
      references(f)
    }
  }
  @ViewBuilder private func references(_ f: Fault) -> some View {
    if !s.eligibleReferences {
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

struct SignalSeries: Identifiable {
  let source: String
  let signal: String
  let values: [Reading]
  var id: String { source + " / " + signal }
  var label: String { source + "   " + signal }
  var minimum: Double { values.map(\.value).min()! }
  var maximum: Double { values.map(\.value).max()! }
  var range: String { String(format: "%.5g … %.5g · %d samples", minimum, maximum, values.count) }
  var csv: String {
    func field(_ text: String) -> String {
      "\"" + text.replacingOccurrences(of: "\"", with: "\"\"") + "\""
    }
    let columns = field(source) + "," + field(signal)
    return
      (["time_seconds,source,signal,value"]
      + values.map { "\($0.time),\(columns),\($0.value)" }).joined(separator: "\n")
  }
  static func group(_ samples: [Reading]) -> [SignalSeries] {
    Dictionary(grouping: samples, by: { $0.source + " / " + $0.signal }).values.map {
      SignalSeries(source: $0[0].source, signal: $0[0].signal, values: $0)
    }.sorted { $0.id < $1.id }
  }
}

private struct MonitorPanel: View {
  @ObservedObject var s: Session
  @State private var confirmObd = false
  @State private var review: MeasurementReview?
  @State private var confirmSdd = false

  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      if s.activeMonitor != nil {
        HStack {
          ProgressView().controlSize(.small)
          Text(s.activeMeasurement.map { $0.module + " · " + $0.identifier } ?? "OBD recording")
            .font(.headline)
          Text("\(s.pendingReadings.count) samples").foregroundStyle(.secondary)
          Spacer()
          Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopMonitor() }
            .disabled(s.stopping)
        }
        if let m = s.activeMeasurement {
          Text(m.title + " · " + m.source).fixedSize(horizontal: false, vertical: true)
        }
      } else {
        HStack {
          Picker("Monitor", selection: $s.useSddMonitor) {
            Text("OBD").tag(false)
            Text("SDD").tag(true)
          }.labelsHidden().pickerStyle(.segmented).frame(width: 142)
          Spacer()
          Picker("Transport", selection: $s.transportSerial) {
            Text("Direct USB").tag(false)
            Text("USB serial").tag(true)
          }.labelsHidden().pickerStyle(.segmented).fixedSize()
          if s.useSddMonitor {
            Button("Review recording…") {
              guard let current = s.measurementReview() else { return }
              review = current
              confirmSdd = true
            }.disabled(s.measurementReview() == nil)
              .alert("Start SDD recording?", isPresented: $confirmSdd, presenting: review) {
                checked in
                Button("Cancel", role: .cancel) {}
                Button("Run on test bus") {
                  s.runAdapter(.monitor, route: .hs11, serial: checked.serial, measurement: checked)
                }
              } message: { checked in
                Text(checked.warning)
              }
          } else {
            Button("Review recording…") { confirmObd = true }.disabled(s.unsavedLog != nil)
              .alert("Start OBD recording?", isPresented: $confirmObd) {
                Button("Cancel", role: .cancel) {}
                Button("Run on test bus") {
                  s.runAdapter(.monitor, route: .hs11, serial: s.transportSerial)
                }
              } message: {
                Text(
                  AdapterAction.monitor.warning(
                    .hs11, serial: s.transportSerial, year: s.profile.year))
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
    return manufacturer
      ? "Isolated bench only · requires a matching VIN reply · hardware and routes unverified"
      : "Isolated bench only · up to 36 reads · hardware unverified"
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
        let current = options.first { $0.key == s.monitorKey }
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
            Text(
              current.map { $0.module + " · " + $0.identifier + " · " + $0.title }
                ?? "Choose module and measurement…"
            ).lineLimit(1).truncationMode(.tail)
          }
          if let current { Text(current.source).tagText() }
        }
      }
    }
  }
}

struct TelemetryView: View {
  @ObservedObject var s: Session
  @State private var selected: String?
  var isRecording: Bool { s.activeMonitor != nil }
  var body: some View {
    let series = SignalSeries.group(isRecording ? s.pendingReadings : s.capture?.samples ?? [])
    let visible = series.filter { s.focusMeasurement == nil || $0.source == s.focusMeasurement }
    let current = visible.first { $0.id == selected } ?? visible.first
    return VStack(alignment: .leading, spacing: 14) {
      if !isRecording { SessionBar(s: s) }
      MonitorPanel(s: s)
      if let current {
        HStack {
          Text(isRecording ? "Incoming readings" : "Recorded readings").font(.headline)
          Spacer()
          if s.focusMeasurement != nil { Button("All sources") { s.focusMeasurement = nil } }
          Button("Export channel…") { s.save(current.csv, "Telemetry.csv") }
        }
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
      } else {
        EmptyCapture(
          icon: "waveform.path.ecg",
          title: isRecording ? "Waiting for a supported response" : "No decoded readings",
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
      return "The module must return a matching VIN before its measurement can be read."
    }
    if isRecording {
      return "Only responses matching the advertised PID mask appear during recording."
    }
    if s.useSddMonitor {
      return
        "Choose a measurement to review its requests. To inspect an existing response log, open the matching fields in Code index."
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
      if line.values.count > 1 {
        Trace(samples: line.values.suffix(3000).map(\.value)).frame(height: 106)
      }
      Text(line.range).monospacedDigit()
      Text("Last \(min(3000,line.values.count)) samples in capture order").font(.caption)
        .foregroundStyle(.secondary)
      if !isRecording { Button("Inspect packets") { s.inspect(line.source) } }
    }.card()
  }
}
