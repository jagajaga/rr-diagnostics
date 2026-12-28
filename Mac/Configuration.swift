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
        Label("SDD car configuration summary", systemImage: "doc.text").font(.headline)
        Spacer()
        if s.configuration.report != nil || s.configuration.loading {
          Button("Clear") { s.configuration = ConfigurationReview() }
        }
        Button("Open summary…") { s.openConfiguration() }
          .disabled(s.configuration.loading)
      }
      if s.configuration.loading {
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
