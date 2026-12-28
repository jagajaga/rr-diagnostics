import SwiftUI

@main enum Launch {
  @MainActor static func main() throws {
    guard CommandLine.arguments.contains("--verify-package") else {
      RRDiagnostics.main()
      return
    }
    // A build account without an Aqua login cannot present a foreground window.
    _ = NSApplication.shared
    let session = Session(loadLibrary: false)
    guard Bundle.main.url(forResource: "sample", withExtension: "log") == nil,
      Bundle.main.url(forResource: "RRDiagnostics", withExtension: "icns") != nil,
      session.capture == nil, session.page == .systems
    else { exit(1) }
    if let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] {
      let db = Sdd.open(path: path)
      guard db.hasMeasurements() else { exit(1) }
      let test = analyze(log: "(0.1) can0 701#056205040064\n(0.2) can0 701#0562050400C8")
      let fields = db.observedMeasurements(
        year: 2008, engine: "3.6 TDV8", source: "can0 701", raw: false, packets: test.packets)
      guard let m = fields.first(where: { $0.group == "MY07" && $0.module == "PCM" }),
        db.measurementSeries(
          year: 2008, engine: "3.6 TDV8", key: m.key, source: "can0 701", raw: false,
          packets: test.packets
        ).map({ $0.value }) == [36, 72]
      else { exit(1) }
      session.sdd = db
      session.adopt(test, rawMode: false, synthetic: true)
      session.libraryTab = .measurements
      session.measureRecorded = true
      session.specificFields = true
      session.page = .library
      print("SDD · packaged synthetic TDV8 conversion verified")
    }
    if let folder = ProcessInfo.processInfo.environment["RR_DS2_FIXTURES"] {
      let url = URL(fileURLWithPath: folder).appendingPathComponent("car-koeo-scan.jsonl")
      let trace = analyze(log: try String(contentsOf: url, encoding: .utf8))
      guard trace.responders == ["DS2 00", "DS2 12", "DS2 44"], trace.skipped == 12,
        trace.faults.isEmpty
      else { exit(1) }
      session.adopt(trace, rawMode: false, url: url)
      session.page = .reader
      print("DS2 · packaged external reference scan verified")
    }
    if let db = session.sdd, db.hasGuidance() {
      session.page = .library
      session.libraryTab = .pinpoints
      session.query = "P132B-22"
      let rows = db.pinpoints(year: 2008, engine: "3.6 TDV8", query: session.query)
      guard rows.count == 2, rows[0].linked, rows[0].procedure == rows[1].procedure,
        rows[0].symptom != rows[1].symptom
      else { exit(1) }
      print("SDD · packaged pinpoint references verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_SURVEY_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let scan = analyze(log: log)
      guard scan.udsSources.count == 4,
        scan.udsSources.contains(where: { $0.moduleCandidate == "RLM" && $0.lastRecordCount == 0 }),
        surveyRoutes(year: 2008).count == 20,
        surveyCapture(
          year: 2008, engine: "3.6 TDV8", serial: true, confirmed: false, control: SurveyControl()
        ).log.isEmpty
      else { exit(1) }
      session.adopt(scan, rawMode: false, log: log, synthetic: true)
      session.page = .reader
      print("UDS · packaged two-bus example verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_TELEMETRY_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = analyze(log: log)
      let lines = SignalSeries.group(analysis.samples)
      guard lines.count == 1, lines[0].signal == "RPM",
        lines[0].values.map(\.value) == [800, 832, 936]
      else { exit(1) }
      session.adopt(analysis, rawMode: false, url: URL(fileURLWithPath: path), synthetic: true)
      session.page = .signals
      print("Telemetry · packaged RPM channel verified")
    }
    if let screen = ProcessInfo.processInfo.environment["RR_SCREEN"],
      let page = Page(rawValue: screen)
    {
      session.page = page
    }
    if ProcessInfo.processInfo.environment["RR_MCP_VIEW"] == "1" { session.page = .assistant }
    for width in [960, 1380] {
      let host = NSHostingView(
        rootView: Desk(
          s: session,
          action: AdapterAction(rawValue: ProcessInfo.processInfo.environment["RR_OPERATION"] ?? "")
            ?? .bench, initialClient: .persist, initialUSB: true
        ).frame(
          width: CGFloat(width), height: 720))
      let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: width, height: 720), styleMask: [.borderless],
        backing: .buffered, defer: false)
      window.appearance = NSAppearance(named: .darkAqua)
      window.contentView = host
      window.display()
      RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
      host.layoutSubtreeIfNeeded()
      guard let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds),
        Int(host.bounds.width) == width
      else { exit(1) }
      host.cacheDisplay(in: host.bounds, to: bitmap)
      if let destination = ProcessInfo.processInfo.environment["RR_DIAGNOSTICS_SCREENSHOTS"] {
        try bitmap.representation(using: .png, properties: [:])?.write(
          to: URL(fileURLWithPath: destination).appendingPathComponent("RRDiagnostics-\(width).png")
        )
      }
    }
    print("RRDiagnostics · offscreen windows and package verified")
  }
}

struct RRDiagnostics: App {
  @StateObject private var session = Session()
  var body: some Scene {
    Window("RR Diagnostics  /  L322", id: "desk") {
      Desk(s: session).onReceive(Timer.publish(every: 0.5, on: .main, in: .common).autoconnect()) {
        _ in session.tick()
      }
    }.defaultSize(width: 1120, height: 740)
  }
}
