import SwiftUI
import UniformTypeIdentifiers

// The XML represents an independent SDD session. Keep it out of the capture and its sharing relay.
struct ConfigurationReview {
  let id = UUID()
  var loading = false
  var report: ConfigurationReport?
  var synthetic = false
  var url: URL?

  func sharingArguments(approved: UUID?) -> [String] {
    guard approved == id, let url, let report, report.error.isEmpty,
      report.fingerprint.count == 64, !loading else { return [] }
    return ["--ccf", url.path, report.fingerprint]
  }
  var query = ""
  enum Filter: String, CaseIterable {
    case all = "All"
    case differences = "Differences"
    case missing = "Unavailable"
  }
  var filter = Filter.all

  var visible: [ConfigurationSetting] {
    guard let report else { return [] }
    let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
    return report.settings.filter { item in
      if filter == .differences && item.differences.isEmpty { return false }
      if filter == .missing && item.unavailable.isEmpty { return false }
      if text.isEmpty { return true }
      let fields = [item.key, item.title, item.group, item.scope, item.value, report.active]
      return fields.contains { $0.localizedCaseInsensitiveContains(text) }
        || item.unavailable.contains { $0.localizedCaseInsensitiveContains(text) }
        || item.differences.contains {
          $0.source.localizedCaseInsensitiveContains(text)
            || $0.value.localizedCaseInsensitiveContains(text)
        }
    }
  }

  func yearMismatch(_ year: UInt16) -> Bool {
    guard let report else { return false }
    return report.year != 0 && report.year != year
  }
}

extension Session {
  func openConfiguration() {
    let panel = NSOpenPanel()
    panel.title = "Choose an SDD car configuration summary"
    panel.allowedContentTypes = [.xml]
    guard panel.runModal() == .OK, let url = panel.url else { return }
    configuration = ConfigurationReview(loading: true)
    let id = configuration.id
    Task {
      let result = await Task.detached(priority: .userInitiated) {
        readConfiguration(path: url.path)
      }.value
      guard id == configuration.id else { return }
      configuration = ConfigurationReview(report: result, url: result.error.isEmpty ? url : nil)
    }
  }
}

struct ConfigurationView: View {
  @ObservedObject var s: Session
  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Picker("Configuration source", selection: $s.configurationSource) {
          ForEach(ConfigurationTab.allCases, id: \.self) { Text($0.rawValue) }
        }.pickerStyle(.segmented).labelsHidden().fixedSize()
        Spacer()
        if s.configurationSource == .recording {
          Button("Open raw CAN…") { s.open(rawMode: true) }
            .disabled(s.busy || s.unsavedLog != nil)
          Button("Compare recording…") { s.chooseComparison() }
            .disabled(s.busy || s.broadcastInput == nil || s.broadcastReview.loading)
        } else if s.configurationSource == .summary {
          if s.configuration.report != nil || s.configuration.loading {
            Button("Clear") { s.configuration = ConfigurationReview() }
          }
          Button("Open summary…") { s.openConfiguration() }
            .disabled(s.configuration.loading)
        }
      }
      if s.configurationSource == .recording {
        BroadcastView(s: s)
      } else if s.configurationSource == .heights {
        HeightReview(s: s)
      } else if s.configurationSource == .factory {
        FactoryReview(s: s).id(s.captureRevision.uuidString + s.title)
      } else if s.configuration.loading {
        ProgressView("Opening summary…").controlSize(.small)
      } else if let report = s.configuration.report, report.error.isEmpty {
        review(report).id(s.configuration.id)
      } else {
        VStack(alignment: .leading, spacing: 10) {
          if let report = s.configuration.report {
            Text(report.error).foregroundStyle(amber)
          }
          Text("Compare the settings recorded by SDD").font(.headline)
          Text("Choose a saved CCF summary XML file to see the active values, differences between sources and missing data.")
            .fixedSize(horizontal: false, vertical: true)
          Text("Opening the file leaves the current session and vehicle unchanged.")
            .foregroundStyle(.secondary)
        }.card()
      }
    }
  }

  private func review(_ report: ConfigurationReport) -> some View {
    let visible = s.configuration.visible
    return VStack(alignment: .leading, spacing: 12) {
      HStack {
        if s.configuration.synthetic { Text("SYNTHETIC FILE").tagText(amber) }
        TextField("Setting, value or source", text: $s.configuration.query)
          .textFieldStyle(.roundedBorder)
        Text("\(visible.count) of \(report.settings.count)").foregroundStyle(.secondary)
        Picker("Show settings", selection: $s.configuration.filter) {
          ForEach(ConfigurationReview.Filter.allCases, id: \.self) { Text($0.rawValue) }
        }.pickerStyle(.segmented).labelsHidden().fixedSize()
      }
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 12) {
          summary(report)
          if visible.isEmpty {
            Text("No settings match this filter.").foregroundStyle(.secondary)
          }
          ForEach(visible, id: \.key) { item in
            ConfigurationRow(item: item, active: report.active)
          }
        }.textSelection(.enabled)
      }.id(s.configuration.query + s.configuration.filter.rawValue)
    }
  }

  private func summary(_ report: ConfigurationReport) -> some View {
    let year = report.year == 0 ? "Year unknown" : String(report.year)
    let vehicle = report.vehicle.isEmpty ? "VIN unavailable" : report.vehicle
    return VStack(alignment: .leading, spacing: 9) {
      HStack {
        Text("From file · \(year) · \(vehicle)").fontWeight(.semibold)
        Spacer()
        Text(report.active.isEmpty ? "Active source unknown" : "Active · " + report.active)
          .tagText()
      }
      if s.configuration.yearMismatch(s.profile.year) {
        Text("The file year differs from the selected profile. These settings belong to the file.")
          .foregroundStyle(amber)
      }
      ForEach(report.warnings.indices, id: \.self) { i in
        Label(report.warnings[i], systemImage: "exclamationmark.triangle")
          .foregroundStyle(amber)
      }
      DisclosureGroup("Source details (\(report.sources.count))") {
        VStack(alignment: .leading, spacing: 8) {
          ForEach(report.sources, id: \.name) { source in
            HStack(alignment: .firstTextBaseline) {
              Text(source.name).fontWeight(.medium)
              Text(source.role).foregroundStyle(.secondary)
              Spacer()
              Text("Validity " + (source.validity.isEmpty ? "—" : source.validity))
              Text("Upload " + (source.upload.isEmpty ? "—" : source.upload))
            }
          }
          Text("Codes come from the SDD file. Confirm the vehicle and source before interpreting differences.")
            .foregroundStyle(.secondary)
        }.padding(.top, 6)
      }
    }.fixedSize(horizontal: false, vertical: true).card()
  }
}

private struct ConfigurationRow: View {
  let item: ConfigurationSetting
  let active: String

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      Text(item.title.isEmpty ? item.key : item.title).font(.headline)
      let labels = [item.group, item.scope, item.title.isEmpty ? "" : item.key]
        .filter { !$0.isEmpty }
      if !labels.isEmpty {
        Text(labels.joined(separator: " · ")).font(.callout).foregroundStyle(.secondary)
      }
      Divider()
      valueLine(active, "Active", item.value, mint)
      ForEach(item.differences, id: \.source) { difference in
        valueLine(difference.source, "Different", difference.value, amber)
      }
      if !item.unavailable.isEmpty {
        Text("Unavailable · " + item.unavailable.joined(separator: ", "))
          .foregroundStyle(.secondary)
      }
    }.fixedSize(horizontal: false, vertical: true).card()
  }

  private func valueLine(_ source: String, _ label: String, _ value: String, _ color: Color) -> some View {
    HStack(alignment: .firstTextBaseline, spacing: 10) {
      Text(label).tagText(color).frame(width: 87, alignment: .leading)
      Text(source.isEmpty ? "Unknown source" : source).font(.body.monospaced())
      Spacer(minLength: 12)
      Text(value.isEmpty ? "Unknown value" : value)
        .fontWeight(.medium).multilineTextAlignment(.trailing)
    }
  }
}

enum ConfigurationTab: String, CaseIterable {
  case summary = "SDD summary"
  case recording = "Raw CAN"
  case factory = "Factory files"
  case heights = "Ride height"
}

// A new comparison, capture or profile invalidates any pending result.
// Only the comparison survives here. The other recording never enters the session relay.
struct BroadcastReview {
  let id = UUID()
  var loading = false
  var result: BroadcastComparison?
  var failure: String?
}

private func numbers(_ values: [UInt32]) -> String {
  values.map { String($0) }.joined(separator: ", ")
}

extension ConfigurationBroadcast {
  static let caution = "These blocks may contain configuration data. Their purpose and individual settings are unverified."
  var vehicle: String { "\(year) · \(engine)" }
  var coverage: String { "\(repeated) of \(slots) slots repeated consistently" }
  var detail: String {
    let cycles = completeCycles == 1 ? "1 ordered cycle" : "\(completeCycles) ordered cycles"
    let minimum = minimumRepeats > 0 ? " · Minimum frames per slot · \(minimumRepeats)" : ""
    return "\(frames) frames · \(cycles)" + minimum
  }
  var excluded: [String] {
    var lines = [String]()
    if !conflicts.isEmpty { lines.append("Conflicting slots · " + numbers(conflicts)) }
    if !singles.isEmpty { lines.append("Seen once · " + numbers(singles)) }
    if !missing.isEmpty { lines.append("Missing slots · " + numbers(missing)) }
    return lines
  }
  func matches(_ profile: Profile) -> Bool { year == profile.year && engine == profile.engine }
}

extension BlockDifference {
  var differenceLines: [String] {
    var lines = ["\(comparedBytes) bytes compared"]
    if !excludedSlots.isEmpty { lines.append("Excluded slots · " + numbers(excludedSlots)) }
    if !changedOffsets.isEmpty {
      lines.append("Changed byte offsets (from 0) · " + numbers(changedOffsets))
    } else if comparedBytes > 0 {
      lines.append("No differences in compared bytes")
    }
    return lines
  }
}

extension Session {
  func chooseComparison() {
    let id = broadcastReview.id
    let picker = NSOpenPanel()
    picker.title = "Compare a second raw CAN recording from the same vehicle"
    picker.prompt = "Compare"
    guard picker.runModal() == .OK, let url = picker.url, broadcastReview.id == id else { return }
    compareRecording(url)
  }

  func compareRecording(_ url: URL) {
    guard !busy, !broadcastReview.loading, let first = broadcastInput else { return }
    broadcastReview = BroadcastReview(loading: true)
    let id = broadcastReview.id
    Task {
      do {
        let comparison = try await Task.detached(priority: .userInitiated) {
          let second = try Self.captureText(url)
          return compareBroadcasts(first: first, second: second)
        }.value
        guard id == broadcastReview.id else { return }
        broadcastReview = BroadcastReview(result: comparison)
      } catch {
        guard id == broadcastReview.id else { return }
        broadcastReview = BroadcastReview(failure: error.localizedDescription)
      }
    }
  }
}

private struct BroadcastView: View {
  @ObservedObject var s: Session
  var blocks: [ConfigurationBroadcast] { s.raw ? s.capture?.configurationBroadcasts ?? [] : [] }

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 12) {
        if blocks.isEmpty {
          VStack(alignment: .leading, spacing: 10) {
            if s.raw {
              Text("No matching blocks found").font(.headline)
              Text("The recording may be incomplete or use a different format.")
              if !s.sourceIndex.warnings.isEmpty {
                Text(s.sourceIndex.warnings.joined(separator: " · ")).foregroundStyle(amber)
              }
            } else {
              Text("Compare recordings from the same vehicle").font(.headline)
              Text("Open a raw CAN recording to look for repeated blocks. With a second recording you can check which bytes changed.")
            }
            if s.unsavedLog != nil {
              Text("Save or discard the current session before opening another recording.").foregroundStyle(amber)
            }
          }.card()
        } else {
          HStack {
            Text("Possible configuration blocks").font(.headline)
            if s.example { Text("SYNTHETIC CAPTURE").tagText(amber) }
            Spacer()
            if s.broadcastReview.loading {
              ProgressView().controlSize(.small)
            } else if s.broadcastReview.result != nil || s.broadcastReview.failure != nil {
              Button("Clear comparison") { s.broadcastReview = BroadcastReview() }
            }
          }
          Text(ConfigurationBroadcast.caution)
          if s.broadcastReview.result?.error.isEmpty != true && !s.sourceIndex.warnings.isEmpty {
            Text(s.sourceIndex.warnings.joined(separator: " · ")).foregroundStyle(amber)
          }
          if let failure = s.broadcastReview.failure {
            Text(failure).foregroundStyle(amber)
          } else if let result = s.broadcastReview.result {
            if !result.error.isEmpty {
              Text(result.error).foregroundStyle(amber)
            } else if result.firstGaps > 0 || result.secondGaps > 0 {
              Text("Logged sequence gaps · Current \(result.firstGaps) · Second \(result.secondGaps)")
                .foregroundStyle(amber)
            } else {
              Text("Only slots repeated consistently in both recordings are compared.")
                .foregroundStyle(.secondary)
            }
          } else {
            Text("Compare with the same vehicle and CAN source. Only consistently repeated slots are compared.")
              .foregroundStyle(.secondary)
          }
          ForEach(blocks, id: \.source) { block in
            blockView(block)
          }
        }
      }.textSelection(.enabled)
    }
  }

  private func blockView(_ block: ConfigurationBroadcast) -> some View {
    VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text(block.source).tagText()
        Text(block.kind).font(.headline)
        Spacer()
        Button("Inspect frames") { s.inspect(block.source) }
      }
      if block.kind == "VIN block" {
        HStack {
          Text("Recorded · " + block.vehicle)
          if !block.matches(s.profile) {
            Text("Differs from selected profile").foregroundStyle(amber)
          }
        }
      }
      Text(block.coverage).fontWeight(.medium)
      Text(block.detail).foregroundStyle(.secondary)
      ForEach(block.excluded, id: \.self) { Text($0).foregroundStyle(amber) }
      if let comparison = s.broadcastReview.result, comparison.error.isEmpty {
        Divider()
        if let match = comparison.blocks.first(where: { $0.source == block.source && $0.kind == block.kind }) {
          ForEach(match.differenceLines, id: \.self) { Text($0) }
        } else {
          Text("No comparable block in the second recording").foregroundStyle(amber)
        }
      }
    }.fixedSize(horizontal: false, vertical: true).card()
  }
}

struct HeightSheet {
  static let corners = ["Front left", "Front right", "Rear left", "Rear right"]
  var measured = Array(repeating: "", count: 4)
  var indicated = Array(repeating: "", count: 4)

  func result(year: UInt16) -> HeightComparison? {
    compareHeights(year: year, measuredMm: measured.compactMap { Int16($0) },
                   indicatedMm: indicated.compactMap { Int16($0) })
  }

  func report(year: UInt16) -> String? {
    guard let r = result(year: year) else { return nil }
    var lines = ["L322 \(year) · standard height · operator measurements in mm",
      "Corner,Wheel centre to arch,ECU indication"]
    for i in Self.corners.indices {
      lines.append("\(Self.corners[i]),\(measured[i]),\(indicated[i])")
    }
    lines.append("Axle,Baseline,Left offset,Right offset,Measured L-R,Indicated L-R,Residual")
    for (name, axle) in [("Front", r.front), ("Rear", r.rear)] {
      lines.append("\(name),\(axle.baselineMm),\(axle.leftOffsetMm),\(axle.rightOffsetMm),\(axle.measuredSpreadMm),\(axle.indicatedSpreadMm),\(axle.residualMm)")
    }
    lines.append("Legacy GAP comparison only. No calibration constants or assessment of safety.")
    return lines.joined(separator: "\n")
  }
}

private struct HeightReview: View {
  @ObservedObject var s: Session
  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 14) {
        HStack {
          Text("Standard height comparison").font(.title3.bold())
          Spacer()
          Button("Clear") { s.heights = HeightSheet() }
          Button("Save report…") {
            if let text = s.heights.report(year: s.profile.year) { s.save(text, "Ride height.txt") }
          }.disabled(s.heights.result(year: s.profile.year) == nil)
        }
        if (2006...2009).contains(s.profile.year) {
          Text("Use paired workshop readings at settled standard height on level ground. Enter whole millimetres. Use the current signed ECU height, never the stored sensor constant.")
            .fixedSize(horizontal: false, vertical: true)
          Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 10) {
            GridRow {
              Text("Corner")
              Text("Wheel centre to arch")
              Text("ECU height")
              Text("From baseline")
            }.font(.callout.bold()).foregroundStyle(.secondary)
            ForEach(0..<4) { i in
              GridRow {
                Text(HeightSheet.corners[i])
                TextField("mm", text: $s.heights.measured[i])
                  .accessibilityLabel(HeightSheet.corners[i] + " measured height")
                TextField("± mm", text: $s.heights.indicated[i])
                  .accessibilityLabel(HeightSheet.corners[i] + " ECU indication")
                if let m = Int16(s.heights.measured[i]), m > 0 {
                  Text(signed(Int32(m) - (i < 2 ? 493 : 483))).monospacedDigit()
                } else { Text("—").foregroundStyle(.secondary) }
              }
            }
          }.textFieldStyle(.roundedBorder).card()
          if let r = s.heights.result(year: s.profile.year) {
            HStack(spacing: 12) {
              axle("Front", r.front)
              axle("Rear", r.rear)
            }
          } else {
            Text("Enter four positive physical heights and four signed ECU readings. Baselines are 493 mm front and 483 mm rear.")
              .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          }
          Text("Residual = ECU left–right difference minus physical left–right difference. An even axle can still be high or low on both sides.")
            .fixedSize(horizontal: false, vertical: true)
          Text("GAP discontinued this manual method. Use guided calibration for service. No values are sent to the vehicle.")
            .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        } else {
          Text("The legacy comparison covers 2006–09 L322 profiles. This year is outside that guide.").card()
        }
        Link("Method and limitations ↗", destination: URL(string: "https://github.com/jagajaga/rr-diagnostics/blob/main/docs/ride-height.md")!)
      }.padding(.trailing, 6)
    }
  }

  func signed(_ mm: Int32) -> String { (mm > 0 ? "+" : "") + String(mm) + " mm" }

  func axle(_ name: String, _ a: AxleComparison) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      HStack {
        Text(name + " residual").font(.headline)
        Spacer()
        Text(signed(a.residualMm)).font(.title3.monospacedDigit().bold())
      }
      Text("Measured \(signed(a.measuredSpreadMm))  ·  ECU \(signed(a.indicatedSpreadMm))")
        .font(.callout).monospacedDigit().foregroundStyle(.secondary)
      Text(a.belowThreeMm ? "Magnitude below 3 mm" : "Magnitude at least 3 mm")
        .tagText(a.belowThreeMm ? mint : amber)
    }.card()
  }
}

extension Analysis {
  var factoryCandidates: [String] {
    let parts = moduleParts.filter { !$0.conflict }.compactMap { $0.value }
    return Array(Set(parts + calibrations.flatMap { $0.identifiers })).sorted()
  }
}

private struct FactoryReview: View {
  @ObservedObject var s: Session
  @State private var vin = ""
  @State private var part = ""
  @State private var loading = false
  @State private var result: FactoryPackages?

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 14) {
        Text("Find factory package names").font(.title3.bold())
        Text("Check a VIN, a software number or both against your SDD 169 installer. The two searches are independent. A match cannot establish that the software fits this vehicle.")
          .fixedSize(horizontal: false, vertical: true)
        VStack(alignment: .leading, spacing: 10) {
          HStack {
            Text("L322 VIN").frame(width: 115, alignment: .leading)
            TextField("17 characters", text: $vin)
            if let vins = s.capture?.vins, vins.count == 1 {
              Button("Use session VIN") { vin = vins[0] }
            }
          }
          HStack {
            Text("Software number").frame(width: 115, alignment: .leading)
            TextField("Exact part or calibration ID, without .zip", text: $part)
            if let candidates = s.capture?.factoryCandidates, !candidates.isEmpty {
              Menu("From session") {
                ForEach(candidates, id: \.self) { value in Button(value) { part = value } }
              }.fixedSize()
            }
          }
          Divider()
          HStack {
            Button("Choose SDD installer…") { lookup() }
              .disabled(vin.isEmpty && part.isEmpty)
            if loading {
              ProgressView().controlSize(.small)
              Text("Verifying installer…").foregroundStyle(.secondary)
            }
            Spacer()
            Button("Clear") { vin = ""; part = ""; result = nil }
          }
        }.textFieldStyle(.roundedBorder).disabled(loading).card()
        if let result {
          VStack(alignment: .leading, spacing: 10) {
            if !result.error.isEmpty { Text(result.error).foregroundStyle(amber) }
            else {
              if !vin.isEmpty {
                Text("As-built archive").font(.headline)
                Text(result.asBuilt.isEmpty ? "No exact VIN match" : result.asBuilt)
              }
              if !part.isEmpty {
                Text("Software archive").font(.headline)
                Text(result.software.isEmpty ? "No exact number match" : result.software)
                if !result.software.isEmpty {
                  let lists = [result.current ? "Current" : "", result.legacy ? "Legacy" : ""].filter { !$0.isEmpty }
                  Text(lists.joined(separator: " + ") + "  ·  " + String(result.sizeBytes) + " bytes").foregroundStyle(.secondary)
                }
              }
            }
          }.textSelection(.enabled).card()
        }
        Text("Local lookup only. The installer is read without launching it. No package is downloaded or flashed. This lookup stays outside the shared session.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        Link("Package sources and limits ↗", destination: URL(string: "https://github.com/jagajaga/rr-diagnostics/blob/main/docs/factory-packages.md")!)
      }.padding(.trailing, 6)
    }
    .onChange(of: vin) { result = nil }
    .onChange(of: part) { result = nil }
  }

  private func lookup() {
    let panel = NSOpenPanel()
    panel.title = "Select the original SDD 169.00.001 full installer"
    guard !loading, panel.runModal() == .OK, let url = panel.url else { return }
    loading = true
    result = nil
    let queryVIN = vin
    let queryPart = part
    Task {
      let r = await Task.detached(priority: .userInitiated) {
        factoryPackages(path: url.path, vin: queryVIN, part: queryPart)
      }.value
      if queryVIN == vin && queryPart == part { result = r }
      loading = false
    }
  }
}
