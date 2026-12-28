import SwiftUI

enum CanRoute: String, CaseIterable {
  case hs29, ms29, hs11, ms11
  var medium: Bool { self == .ms29 || self == .ms11 }
  var width: Int { self == .ms29 || self == .hs29 ? 29 : 11 }
  var label: String { (medium ? "MS" : "HS") + " · \(width)-bit" }
  var wiring: String { medium ? "125 kbit/s · pins 3 and 11" : "500 kbit/s · pins 6 and 14" }
}

enum AdapterAction: String, CaseIterable {
  case bench, board, listen, uds, survey, obd, scan
  var label: String {
    switch self {
    case .bench: return "USB self-check"
    case .board: return "Read board identity"
    case .listen: return "Record CAN traffic"
    case .uds: return "Discover UDS responders"
    case .survey: return "Scan both CAN buses"
    case .obd: return "Read OBD identity"
    case .scan: return "Scan OBD responses"
    }
  }
  var selectable: Bool { self == .listen || self == .uds }
  var usesCAN: Bool { selectable || self == .survey || self == .obd || self == .scan }
  func operation(_ route: CanRoute) -> String {
    if self == .listen && route == .hs11 { return "listen" }
    return selectable ? rawValue + "-" + route.rawValue : rawValue
  }
  var detail: String {
    switch self {
    case .bench:
      return
        "Disconnect from the vehicle. Open the USB interface, check for an interrupt and close."
    case .board:
      return "Disconnect from the vehicle. Request an echo and board information over USB."
    case .listen:
      return
        "Request listen-only mode for four seconds. No diagnostic requests. Electrical silence is unverified."
    case .survey:
      return
        "Check VIN (22 F1 90) at each candidate address. Read faults (19 02 AF) only after a matching VIN. Includes ISO-TP flow control."
    case .uds:
      return
        "Read VIN (22 F1 90) at fixed JLR addresses. Request faults (19 02 AF) only after an L322 VIN matches the address width. Includes ISO-TP flow control."
    case .scan:
      return
        "Request ECU names, stored, pending and permanent codes, coolant, RPM and speed. Send 09 0A, 03, 07, 0A, 01 05, 01 0C and 01 0D to 7DF. Flow control on 7E0 and 7E1 for 7E8 and 7E9."
    case .obd:
      return
        "Send 01 00 and 09 02 to 7DF for supported PIDs and VIN. The adapter can send flow control on 7E0 for replies on 7E8."
    }
  }
  func details(_ serial: Bool) -> String {
    if serial && self == .board {
      return
        "Disconnect from the vehicle. Request board information once over the macOS serial port."
    }
    return detail
  }
  func warning(_ route: CanRoute, serial: Bool = false, year: UInt16 = 0) -> String {
    if self == .survey {
      let candidates = surveyRoutes(year: year)
      guard !candidates.isEmpty else { return "No two-bus scan for this model year." }
      let addresses = ["hs0", "ms0"].map { bus in
        let ids = candidates.filter { $0.source.hasPrefix(bus + " ") }.map(\.requestId)
        return bus.uppercased() + "  " + ids.joined(separator: "  ")
      }.joined(separator: "\n")
      return (serial ? "USB serial" : "Direct USB") + " · \(year) L322. " + detail
        + "\n\n" + addresses
        + "\n\nIsolated test buses only. HS 500 kbit/s on 6/14, then MS 125 kbit/s on 3/11. This may start the firmware, wake modules and replace the open session. Close other tools. Hardware and routes are unverified."
    }
    let path = selectable ? route : .hs11
    let addresses = self == .uds ? " " + jlrTargets(operation: operation(route)) + "." : ""
    return (serial && self != .bench ? "USB serial · " : "Direct USB · ") + details(serial)
      + addresses
      + (usesCAN
        ? " Isolated test bus only · \(path.label) · \(path.wiring). This may start the adapter firmware and affect the bus. The capture will replace the open session."
        : "") + " Close other adapter tools first. Hardware support is unverified."
  }
}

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
  @Published var captureURL: URL?
  @Published var capture: Analysis?
  @Published var usb = "Scan to list USB hardware on this Mac."
  @Published var adapterActive = false
  @Published var activeSurvey: SurveyControl?
  @Published var surveyStep = 0
  @Published var stopping = false
  func stopSurvey() {
    activeSurvey?.stop()
    stopping = true
  }
  @Published var unsavedLog: String?
  enum LibraryTab { case faults, pinpoints, measurements }
  @Published var libraryTab = LibraryTab.faults
  @Published var measureRecorded = false
  @Published var specificFields = false
  private let relay = AppRelay()
  @Published private(set) var listening = false
  @Published var request: RelayRequest?
  @Published private(set) var requestedCapture: UUID?
  private var originalLog: String?
  private var scanningFor: UInt64?
  func allowRequests(_ enabled: Bool, home: URL = FileManager.default.homeDirectoryForCurrentUser) {
    if enabled {
      let problem = relay.start(home: home.path)
      listening = problem.isEmpty
      if !listening { notice = problem }
    } else {
      relay.stop()
      listening = false
      refreshRequest()
    }
  }
  func refreshRequest() {
    let next = listening ? relay.poll() : nil
    if next?.id != request?.id {
      if let scanningFor, scanningFor == request?.id { stopSurvey() }
      requestedCapture = next?.survey == false && originalLog != nil ? captureRevision : nil
    }
    if next != request { request = next }
  }
  func decline(_ id: UInt64) {
    relay.dismiss(id: id)
    refreshRequest()
  }
  var canShare: Bool {
    requestedCapture == captureRevision && capture != nil && originalLog?.isEmpty == false
  }
  func share(_ id: UInt64, revision: UUID) {
    refreshRequest()
    guard request?.id == id, revision == captureRevision, canShare, !busy,
      let originalLog,
      relay.share(id: id, confirmed: true, raw: raw, synthetic: example, log: originalLog)
    else {
      notice = "The request or capture changed, expired or cannot be shared."
      return
    }
    refreshRequest()
  }
  func discardCapture() {
    if let request, requestedCapture != nil { decline(request.id) }
    originalLog = nil
    captureRevision = UUID()
    unsavedLog = nil
    capture = nil
    selectedSource = ""
    counts = [:]
  }
  @Published var captureRevision = UUID()
  @Published var query = ""
  @Published var sdd: Sdd?
  @Published var importing = false
  let libraryURL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[
    0
  ]
  .appendingPathComponent("RRDiagnostics/SDD169.json")
  @Published var busy = false
  private var sim: Simulator
  private var csv = [String]()
  private var draft: Profile?
  private var input = ""
  var title: String { "\(profile.year)  ·  \(profile.engine)" }
  init(loadLibrary: Bool = true) {
    let p = options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!
    profile = p
    let device = Simulator(engine: p.engine, year: p.year)
    sim = device
    live = device.snapshot()
    offsets = live.corners
    warmup()
    if loadLibrary && FileManager.default.fileExists(atPath: libraryURL.path) {
      let db = Sdd.open(path: libraryURL.path)
      if db.problem().isEmpty { sdd = db } else { notice = db.problem() }
    }
  }
  func selectInstaller() {
    guard !importing else { return }
    let panel = NSOpenPanel()
    panel.title = "Choose your licensed copy of SDD_169.00.001_FULL.exe"
    panel.prompt = "Import SDD data"
    guard panel.runModal() == .OK, let url = panel.url else { return }
    importing = true
    let dest = libraryURL
    Task {
      defer { importing = false }
      do {
        let db = try await Task.detached(priority: .userInitiated) {
          let result = Sdd.importInstaller(path: url.path)
          guard result.problem().isEmpty else { return result }
          try Session.cache(result, at: dest)
          return result
        }.value
        if db.problem().isEmpty { sdd = db } else { notice = db.problem() }
      } catch { notice = error.localizedDescription }
    }
  }
  nonisolated static func cache(_ db: Sdd, at dest: URL) throws {
    let dir = dest.deletingLastPathComponent()
    let fm = FileManager.default
    try fm.createDirectory(
      at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    let tmp = dir.appendingPathComponent(UUID().uuidString)
    guard fm.createFile(atPath: tmp.path, contents: nil, attributes: [.posixPermissions: 0o600])
    else {
      throw CocoaError(.fileWriteUnknown)
    }
    defer { try? fm.removeItem(at: tmp) }
    let handle = try FileHandle(forWritingTo: tmp)
    try handle.write(contentsOf: db.exportIndex())
    try handle.close()
    guard Sdd.open(path: tmp.path).problem().isEmpty else { throw CocoaError(.fileReadCorruptFile) }
    if fm.fileExists(atPath: dest.path) {
      _ = try fm.replaceItemAt(dest, withItemAt: tmp, options: .usingNewMetadataOnly)
    } else {
      try fm.moveItem(at: tmp, to: dest)
    }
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
    if listening { refreshRequest() }
    if let control = activeSurvey { surveyStep = Int(control.progress()) }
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
  @discardableResult func save(_ value: String, _ file: String) -> URL? {
    let panel = NSSavePanel()
    panel.nameFieldStringValue = file
    if panel.runModal() == .OK, let url = panel.url {
      do {
        try value.write(to: url, atomically: true, encoding: .utf8)
        return url
      } catch {
        notice = error.localizedDescription
      }
    }
    return nil
  }
  func saveLog() {
    guard let log = unsavedLog, let url = save(log, raw ? "CAN.log" : "Responses.log") else {
      return
    }
    input = url.lastPathComponent
    captureURL = url
    unsavedLog = nil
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
  typealias SurveyRunner = @Sendable (UInt16, String, Bool, SurveyControl) -> VehicleCapture
  func runAdapter(
    _ action: AdapterAction, route: CanRoute, serial: Bool, requestID: UInt64? = nil,
    runSurvey: @escaping SurveyRunner = { year, engine, serial, control in
      surveyCapture(year: year, engine: engine, serial: serial, confirmed: true, control: control)
    }
  ) {
    guard !busy && (!action.usesCAN || unsavedLog == nil) else { return }
    if let requestID {
      refreshRequest()
      guard let request, request.id == requestID, request.survey, !request.shared,
        requestedCapture == nil, action == .survey, !surveyRoutes(year: profile.year).isEmpty
      else {
        notice = "This scan request is no longer available."
        return
      }
      scanningFor = requestID
    }
    busy = true
    let year = profile.year
    let engine = profile.engine
    let survey = action == .survey ? SurveyControl() : nil
    activeSurvey = survey
    surveyStep = 0
    stopping = false
    adapterActive = true
    usb = action.label + "…"
    Task {
      defer {
        busy = false
        adapterActive = false
        activeSurvey = nil
        scanningFor = nil
      }
      let (report, log) = await Task.detached {
        let header = [action.label, Date().ISO8601Format(), usbDescriptors(id: "18E1:0104")]
        if action == .bench {
          return ((header + [mongooseBench(confirmed: true)]).joined(separator: "\n"), "")
        }
        if let survey {
          let result = runSurvey(year, engine, serial, survey)
          return ((header + [result.note]).joined(separator: "\n"), result.log)
        }
        let result = jlrCapture(
          operation: (serial ? "cdc-" : "") + action.operation(route), confirmed: true)
        return ((header + [result.note]).joined(separator: "\n"), result.log)
      }.value
      usb = report
      if !log.isEmpty {
        let result = await Task.detached { inspectLog(log: log, raw: action == .listen) }.value
        adopt(result, rawMode: action == .listen, log: log)
        if let requestID, request?.id == requestID {
          requestedCapture = captureRevision
          page = .reader
        }
      } else if action.usesCAN {
        if let requestID {
          decline(requestID)
          notice = "No new data to share. Review USB devices for details."
        }
        usb += "\nNo data captured. The open session is unchanged."
      }
    }
  }
  func adopt(
    _ result: Analysis, rawMode: Bool, url: URL? = nil, log: String? = nil, synthetic: Bool = false,
    sourceText: String? = nil
  ) {
    if let request, requestedCapture != nil { decline(request.id) }
    originalLog = log ?? sourceText
    raw = rawMode
    example = synthetic
    counts = result.packets.reduce(into: [:]) { $0[$1.source, default: 0] += 1 }
    selectedSource = counts.keys.sorted().first ?? ""
    captureURL = url
    unsavedLog = log
    input = url?.lastPathComponent ?? (rawMode ? "Raw CAN · unsaved" : "Responses · unsaved")
    capture = result
    captureRevision = UUID()
  }
  func scan() {
    busy = true
    Task {
      usb = await Task.detached { usbInventory() }.value
      busy = false
    }
  }
  func read(_ url: URL, rawMode: Bool = false, synthetic: Bool = false) {
    guard !busy && unsavedLog == nil else { return }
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
        adopt(result, rawMode: rawMode, url: url, synthetic: synthetic, sourceText: str)
      } catch { notice = error.localizedDescription }
    }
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
        "Malformed \(a.damaged) · unsupported \(a.skipped) · sequence gaps \(a.sequenceGaps)",
      ]
        + a.udsSources.map { $0.source + "  " + $0.evidence }
        + a.packets.map { packet in
          let hex = packet.bytes.map { String(format: "%02X", $0) }.joined()
          return
            "\(packet.time)  \(packet.source)  \(hex)  \(packet.description ?? "Uninterpreted")"
        }).joined(separator: "\n"), "Decoded.txt")
  }
}

extension UdsSource {
  var evidence: String {
    var parts = [String]()
    if let moduleCandidate { parts.append(moduleCandidate + " candidate") }
    if vinReply { parts.append("VIN reply") }
    if let count = lastRecordCount, let mask = statusAvailability {
      parts.append(
        "Last fault reply · \(count) " + (count == 1 ? "record" : "records")
          + String(format: " · status mask %02X", mask))
    } else {
      parts.append("No decoded fault reply")
    }
    if let lastNegative { parts.append("Last negative · " + lastNegative) }
    return parts.joined(separator: "   /   ")
  }
}
