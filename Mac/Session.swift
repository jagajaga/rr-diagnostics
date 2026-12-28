import SwiftUI

enum Page: String, CaseIterable {
  case reader = "Session"
  case explore = "Signal explorer"
  case library = "Code index"
  case adapter = "USB devices"
  case assistant = "AI connection"
  case modules = "Modules"
  case signals = "Telemetry"
  case workshop = "Workshop"
  var icon: String {
    switch self {
    case .modules: return "square.grid.2x2"
    case .signals: return "waveform.path.ecg"
    case .workshop: return "wrench.and.screwdriver"
    case .explore: return "chart.xyaxis.line"
    case .reader: return "doc.text.magnifyingglass"
    case .library: return "books.vertical"
    case .assistant: return "point.3.connected.trianglepath.dotted"
    case .adapter: return "cable.connector"
    }
  }
}
let channels = ["Engine speed", "Coolant", "Manifold pressure", "Voltage", "Reservoir"]
let units = ["rpm", "°C", "kPa", "V", "bar"]
struct Change: Identifiable {
  let id = UUID()
  let key: String
  let label: String
  var index: Int = 0
  var offsets: [Int32] = []
}
@MainActor final class Session: ObservableObject {
  let options = profiles()
  @Published var profile: Profile
  @Published var page = Page.reader
  @Published var raw = false
  @Published var selectedSource = ""
  @Published var counts = [String: Int]()
  @Published var example = false
  @Published var vin = ""
  @Published var notice = ""
  @Published var pending: Change?
  @Published var live: Snapshot
  @Published var points = [[Double]]()
  @Published var recording = false
  @Published var selected = 0
  @Published var offsets: [Int32] = [0, 0, 0, 0]
  @Published var capture: Analysis?
  @Published var usb = "Scan to list USB hardware on this Mac."
  @Published var query = ""
  @Published var busy = false
  private var sim: Simulator
  private var csv = [String]()
  private var draft: Profile?
  private var input = ""
  var title: String { "\(profile.year)  ·  \(profile.engine)" }
  init() {
    let p = options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!
    profile = p
    let device = Simulator(engine: p.engine, year: p.year)
    sim = device
    live = device.snapshot()
    offsets = live.corners
    warmup()
  }
  func warmup() {
    points = (0..<80).map { _ in sim.step() }
    live = sim.snapshot()
  }
  func choose(_ p: Profile) {
    draft = p
    pending = Change(
      key: "profile",
      label:
        "Start \(p.year) \(p.engine)? This resets simulated changes and discards any unsaved recording."
    )
  }
  func confirm(_ change: Change) {
    if change.key == "profile", let p = draft {
      profile = p
      recording = false
      csv = []
      sim = Simulator(engine: p.engine, year: p.year)
      warmup()
      offsets = live.corners
      draft = nil
      page = .modules
    } else if sim.apply(
      action: change.key, index: UInt32(change.index), offsets: change.offsets, confirmed: true)
    {
      live = sim.snapshot()
    } else {
      notice = "Action declined by simulator. Check offsets and compressor state."
    }
  }
  func tick() {
    let row = sim.step()
    if page == .signals || recording {
      points.append(row)
      if points.count > 120 { points.removeFirst() }
    }
    if live.pump > 0 || page == .signals { live = sim.snapshot() }
    if recording {
      csv.append(
        ([Date().ISO8601Format(.iso8601(timeZone: .gmt, includingFractionalSeconds: true))]
          + row.map { String($0) }).joined(separator: ","))
      if csv.count >= 100000 {
        recording = false
        notice = "Recording limit reached. Export the CSV."
      }
    }
  }
  var count: Int { csv.count }
  var report: String {
    let summary = live.modules.map {
      "\($0.name)   \($0.bus)   \($0.codes.joined(separator:", "))   \($0.detail)"
    }
    return
      ([
        "RR DIAGNOSTICS / SIMULATION ONLY / NO VEHICLE DATA", Date().ISO8601Format(),
        "L322 " + title,
        profile.network,
      ] + summary + ["Corner offsets mm: \(live.corners)", "Service days: \(live.service)"]
      + live.history).joined(separator: "\n")
  }
  func save(_ value: String, _ file: String) {
    let panel = NSSavePanel()
    panel.nameFieldStringValue = file
    if panel.runModal() == .OK, let url = panel.url {
      do { try value.write(to: url, atomically: true, encoding: .utf8) } catch {
        notice = error.localizedDescription
      }
    }
  }
  func exportCSV() {
    save(
      (["utc,rpm,coolant_c,map_kpa,volts,reservoir_bar"] + csv).joined(separator: "\n"),
      "Simulation-\(profile.year)-\(profile.engine).csv")
  }
  func compare() {
    let p = NSOpenPanel()
    if p.runModal() == .OK, let url = p.url {
      do {
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        let data = try file.read(upToCount: 4_194_305) ?? Data()
        guard data.count <= 4_194_304 else {
          notice = "Maximum stream size is 4 MiB."
          return
        }
        usb = inspectStream(bytes: data)
      } catch { notice = error.localizedDescription }
    }
  }
  func scan() {
    busy = true
    Task {
      usb = await Task.detached { usbInventory() }.value
      busy = false
    }
  }
  func read(_ url: URL, rawMode: Bool = false, synthetic: Bool = false) {
    busy = true
    Task {
      defer { busy = false }
      do {
        let f = try FileHandle(forReadingFrom: url)
        defer { try? f.close() }
        let bytes = try f.read(upToCount: 8_388_609) ?? Data()
        guard bytes.count <= 8_388_608, let str = String(data: bytes, encoding: .utf8) else {
          notice = "Select a UTF-8 capture up to 8 MiB."
          return
        }
        let result = await Task.detached { inspectLog(log: str, raw: rawMode) }.value
        raw = rawMode
        example = synthetic
        counts = result.packets.reduce(into: [:]) { $0[$1.source, default: 0] += 1 }
        selectedSource = counts.keys.sorted().first ?? ""
        input = url.lastPathComponent
        capture = result
      } catch { notice = error.localizedDescription }
    }
  }
  func copyConfiguration(withFile: Bool, rawMode: Bool = false) {
    var args = [String]()
    if withFile {
      let picker = NSOpenPanel()
      picker.message =
        "Only select a diagnostic log you intend to share with your AI client. This may include VINs. The file is read again each time the server starts."
      picker.prompt = "Include in configuration"
      guard picker.runModal() == .OK, let url = picker.url else { return }
      args = [rawMode ? "--raw" : "--capture", url.path]
    }
    let path = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/rr-mcp").path
    let config: [String: Any] = ["mcpServers": ["rr-diagnostics": ["command": path, "args": args]]]
    do {
      let json = try JSONSerialization.data(
        withJSONObject: config, options: [.prettyPrinted, .withoutEscapingSlashes])
      NSPasteboard.general.clearContents()
      NSPasteboard.general.setString(String(decoding: json, as: UTF8.self), forType: .string)
      notice =
        "Configuration copied. Merge it into your local MCP client and restart the connection."
    } catch { notice = error.localizedDescription }
  }
  func open(rawMode: Bool = false) {
    let p = NSOpenPanel()
    p.canChooseDirectories = false
    if p.runModal() == .OK, let url = p.url { read(url, rawMode: rawMode) }
  }
  var fileName: String { example ? "Synthetic example" : input }
  func exportTrace(_ a: Analysis) {
    save(
      ([
        "RR DIAGNOSTICS / \(fileName) · \(raw ? "Raw CAN":"Diagnostic responses")",
        "Verify addressing and DTC format before interpreting.", "VINs \(a.vins)",
        "Malformed \(a.damaged) · unsupported \(a.skipped)",
      ]
        + a.packets.map { packet in
          let hex = packet.bytes.map { String(format: "%02X", $0) }.joined()
          return
            "\(packet.time)  \(packet.source)  \(hex)  \(packet.description ?? "Uninterpreted")"
        }).joined(separator: "\n"), "Decoded.txt")
  }
}
