import Foundation

func testConnection() throws {
  let fm = FileManager.default
  let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try fm.createDirectory(at: root, withIntermediateDirectories: true)
  defer { try? fm.removeItem(at: root) }
  let executable = URL(fileURLWithPath: fm.currentDirectoryPath).appendingPathComponent(
    "out/RRDiagnostics.app/Contents/Helpers/rr-mcp"
  ).path
  let helper = Connection(
    client: .codex, helper: executable, args: ["--capture", "tests/sample.log"])
  let count = try helper.check()
  precondition(count >= 12)
  if let cli = ProcessInfo.processInfo.environment["RR_TEST_CODEX"] {
    setenv("CODEX_HOME", root.path, 1)
    defer { unsetenv("CODEX_HOME") }
    try helper.install(home: root, cliPath: cli)
    let config = root.appendingPathComponent("config.toml")
    let installed = try String(contentsOf: config, encoding: .utf8)
    precondition(installed.contains("rr-diagnostics") && installed.contains("tests/sample.log"))
    try helper.install(home: root, remove: true, cliPath: cli)
    let removed = try String(contentsOf: config, encoding: .utf8)
    precondition(!removed.contains("rr-diagnostics"))
    print("Codex CLI registration and removal passed")
  }
  for client in [Client.desktop, .cursor, .vscode, .persist] {
    let c = Connection(
      client: client, helper: executable, args: ["--raw", "/tmp/with a space.log"])
    let file = root.appendingPathComponent(client.config!)
    try c.install(home: root)
    let initial = try Data(contentsOf: file)
    let raw = try JSONSerialization.jsonObject(with: initial) as! [String: Any]
    precondition(raw[client.key] != nil)
    if client == .persist {
      precondition(file.lastPathComponent == ".claude.json" && c.name == "rr-diagnostics-persist")
      let record = (raw["mcpServers"] as! [String: [String: Any]])[c.name]!
      precondition(
        record["command"] as? String == executable && record["args"] as? [String] == c.args)
      let ask = Connection(client: client, helper: executable, args: ["--app"])
      precondition(
        ask.persistPrompt.contains("request_session")
          && !c.persistPrompt.contains("request_session"))
      let seed = Data(
        #"{"mcpServers":{"rr-diagnostics":{"command":"other"}},"projects":{"example":true}}"#.utf8)
      try seed.write(to: file)
      try ask.install(home: root)
      let merged = try Data(contentsOf: file)
      if let target = ProcessInfo.processInfo.environment["RR_PERSIST_TEST_CONFIG"] {
        try merged.write(to: URL(fileURLWithPath: target))
      }
      try ask.install(home: root, remove: true)
      let restored = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as! NSDictionary
      let expected = try JSONSerialization.jsonObject(with: seed) as! NSDictionary
      precondition(restored == expected)
      print("Claude-Persist · Claude Code source and independent server entry verified")
    }
    try Data("{\"untouched\":1,\"\(client.key)\":{\"another\":{}}}".utf8).write(to: file)
    try c.install(home: root)
    try c.install(home: root)
    try c.install(home: root, remove: true)
    let restored = try String(contentsOf: file, encoding: .utf8)
    precondition(
      restored.contains("another") && restored.contains("untouched")
        && !restored.contains("rr-diagnostics"))
    try Data("invalid".utf8).write(to: file)
    do {
      try c.install(home: root)
      fatalError("Invalid settings overwritten")
    } catch is ConnectionError {}
    let unchanged = try String(contentsOf: file, encoding: .utf8)
    precondition(unchanged == "invalid")
  }
  print("Settings merge, remove, invalid settings and MCP checks passed")
}

@MainActor func testRelay() throws {
  typealias Object = [String: Any]
  let fm = FileManager.default
  let root = URL(fileURLWithPath: "/tmp/rr-" + UUID().uuidString)
  try fm.createDirectory(at: root, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: root) }
  let s = Session(loadLibrary: false)
  let p = Process()
  let bundled = fm.currentDirectoryPath + "/out/RRDiagnostics.app/Contents/Helpers/rr-mcp"
  p.executableURL = URL(
    fileURLWithPath: ProcessInfo.processInfo.environment["RR_HELPER"] ?? bundled)
  p.arguments = ["--app"]
  p.environment = ["HOME": root.path]
  let input = Pipe()
  let output = Pipe()
  p.standardInput = input
  p.standardOutput = output
  try p.run()
  defer {
    s.allowRequests(false)
    input.fileHandleForWriting.closeFile()
    if p.isRunning { p.terminate() }
    p.waitUntilExit()
  }
  var sequence = 0
  func rpc(_ method: String, _ params: Object, notify: Bool = false) -> Object {
    sequence += 1
    var msg: Object = ["jsonrpc": "2.0", "method": method, "params": params]
    if !notify { msg["id"] = sequence }
    let bytes = try! JSONSerialization.data(withJSONObject: msg)
    input.fileHandleForWriting.write(bytes + Data([10]))
    if notify { return [:] }
    var line = Data()
    while line.last != 10 {
      var fd = pollfd(
        fd: output.fileHandleForReading.fileDescriptor, events: Int16(POLLIN), revents: 0)
      precondition(poll(&fd, 1, 5000) > 0, "MCP timeout")
      let chunk = output.fileHandleForReading.availableData
      precondition(!chunk.isEmpty)
      line.append(chunk)
    }
    let reply = try! JSONSerialization.jsonObject(with: line) as! Object
    precondition(reply["id"] as? Int == sequence)
    return reply
  }
  func call(_ tool: String, _ args: Object = [:], reject: Bool = false) -> Object {
    let response = rpc("tools/call", ["name": tool, "arguments": args])
    let result = response["result"] as? Object
    if reject {
      precondition(response["error"] != nil || result?["isError"] as? Bool == true)
      return [:]
    }
    let text = (result!["content"] as! [Object])[0]["text"] as! String
    return try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! Object
  }
  func waitFor(_ state: String) {
    for _ in 0..<150 {
      s.refreshRequest()
      let coverage = call("coverage")
      let session = coverage["app_session"] as! Object
      if session["state"] as? String == state {
        precondition(coverage["operator_capture"] as? Bool == (state == "ready"))
        return
      }
      Thread.sleep(forTimeInterval: 0.01)
    }
    fatalError("Expected " + state)
  }
  func ask(_ action: String) -> UInt64 {
    let reply = call("request_session", ["action": action])
    waitFor("waiting")
    let r = s.request!
    precondition(reply["code"] as? String == r.code && r.survey == (action == "survey"))
    precondition(!s.busy && !s.adapterActive)
    return r.id
  }
  _ = rpc(
    "initialize",
    [
      "protocolVersion": "2025-06-18", "capabilities": Object(),
      "clientInfo": ["name": "Claude Persist", "version": "1"],
    ])
  _ = rpc("notifications/initialized", [:], notify: true)
  waitFor("idle")
  _ = call("collect_usb", ["wait_seconds": 0], reject: true)
  _ = call("request_session", ["action": "current"], reject: true)
  s.allowRequests(true, home: root)
  precondition(s.listening)
  _ = call("request_session", ["action": "survey", "year": 2008], reject: true)
  _ = call("request_session", ["action": "write"], reject: true)
  let fixture = try String(contentsOfFile: "tests/sample.log", encoding: .utf8)
  let survey = try String(contentsOfFile: "tests/survey.log", encoding: .utf8)
  s.adopt(analyze(log: fixture), rawMode: false, synthetic: true, sourceText: fixture)
  let first = ask("current")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  _ = call("request_session", ["action": "survey"], reject: true)
  s.share(first, revision: s.captureRevision)
  waitFor("ready")
  let report = call("diagnose_session")
  precondition((report["app_session"] as! Object)["synthetic"] as? Bool == true)
  precondition(report["raw_can"] as? Bool == false && report["packet_count"] as! Int > 0)
  s.decline(first)
  waitFor("closed")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  let stale = ask("current")
  let old = s.captureRevision
  s.adopt(inspectLog(log: fixture, raw: true), rawMode: true, synthetic: true, sourceText: fixture)
  s.share(stale, revision: old)
  waitFor("closed")
  let raw = ask("current")
  s.share(raw, revision: s.captureRevision)
  waitFor("ready")
  precondition(call("diagnose_session")["raw_can"] as? Bool == true)
  _ = call("request_session", ["action": "release"])
  waitFor("idle")
  func finish() {
    let until = Date().addingTimeInterval(5)
    while s.busy && until > Date() { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
    precondition(!s.busy)
  }
  let empty = ask("survey")
  precondition(!s.canShare)
  s.runAdapter(.survey, route: .hs29, serial: true, requestID: empty) { _, _, _, _ in
    VehicleCapture(note: "Test failure", log: "")
  }
  finish()
  precondition(s.raw && !s.canShare)
  waitFor("closed")
  let fresh = ask("survey")
  s.runAdapter(.survey, route: .hs29, serial: false, requestID: fresh) { year, engine, serial, _ in
    precondition(year == 2008 && engine == "3.6 TDV8" && !serial)
    return VehicleCapture(
      note: "Incomplete session · Stopped by operator · 12 received frames", log: survey)
  }
  finish()
  precondition(s.canShare && s.page == .reader)
  waitFor("waiting")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  s.share(fresh, revision: s.captureRevision)
  waitFor("ready")
  precondition(call("diagnose_session")["uds_source_count"] as? Int == 4)
  precondition(
    (call("diagnose_session")["scan_outcome"] as? Object)?["operator_stop"] as? Bool == true)
  s.allowRequests(false)
  waitFor("closed")
  print(
    "App and MCP · matching, revocation, stale session, raw and review of synthetic scans passed")
}

@MainActor func testDiagnostics() throws {
  let s = Session(loadLibrary: false)
  precondition(s.page == .systems && s.capture == nil && s.diagnosticReport.isEmpty)
  let scan = try String(contentsOfFile: "tests/survey.log", encoding: .utf8)
  let dec = analyze(log: scan)
  s.adopt(dec, rawMode: false, log: scan, synthetic: true)
  let x = s.sourceIndex
  precondition(x.ordered.count == 4 && x.ordered.first == "hs0 18DAF110")
  precondition(x.title("hs0 18DAF110") == "Powertrain" && x.title("hs0 18DAF118") == "hs0 18DAF118")
  precondition(x.result("hs0 18DAF12B") == "0 in reply" && x.result("ms0 18DAF180") == "Negative")
  precondition(x.result("unseen") == "No data")
  precondition(
    s.vehicleMatches && s.eligibleReferences
      && dec.faults[0].statusFlags == ["Test failed", "Confirmed"])
  let extra = "(0.13) hs0 18DAF110#07590201132B2209"
  let other = analyze(log: scan + extra)
  precondition(other.faults[0].availability == 0xaf && other.faults[1].availability == 1)
  precondition(other.faults[1].statusFlags == ["Test failed"])
  precondition(
    s.diagnosticReport.contains("P132B-22") && s.diagnosticReport.contains("Mask AF")
      && s.diagnosticReport.contains("without matching UDS evidence"))
  s.choose(s.options.first { $0.year == 2006 }!)
  precondition(!s.vehicleMatches && !s.eligibleReferences && s.unsavedLog == scan)
  let fixture = try String(contentsOfFile: "tests/sample.log", encoding: .utf8)
  s.adopt(analyze(log: fixture + scan), rawMode: false, log: fixture + scan, synthetic: true)
  precondition(s.sourceIndex.identity == nil && s.sourceIndex.warnings.contains("Multiple VINs"))
  precondition(!s.diagnosticReport.contains("without matching UDS evidence"))
  s.sessionJournal = "Incomplete session · Stopped by operator"
  precondition(s.captureWarning?.contains("Partial") == true)
  s.sessionJournal += " Cleanup incomplete"
  precondition(s.captureWarning?.contains("Stop testing") == true)
  s.focusFaultSource = "unknown"
  s.discardCapture()
  precondition(s.captureWarning == nil && !s.example && !s.raw && s.fileName.isEmpty)
  precondition(s.focusFaultSource == nil && s.sourceIndex.ordered.isEmpty && s.capture == nil)
  let mixed = fixture + "(1) can1 7E8#04410C0C80\n"
  s.adopt(analyze(log: mixed), rawMode: false, log: mixed, synthetic: true)
  let groups = SignalSeries.group(s.capture!.samples)
  precondition(groups.count == 2 && groups[0].source == "can0 7E8")
  precondition(groups[0].values.count == 3 && groups[0].maximum == 936 && groups[0].minimum == 800)
  precondition(groups[0].csv.split(separator: "\n").count == 4 && !groups[0].csv.contains("can1"))
  precondition(s.capture!.faults.first(where: { $0.service == 0x58 })?.statusFlags == [])
  s.adopt(inspectLog(log: scan, raw: true), rawMode: true, log: scan, synthetic: true)
  precondition(
    s.sourceIndex.identity == nil && s.sourceIndex.groups.isEmpty && s.sourceIndex.uds.isEmpty)
  let obd = "(1) hs0 7E8#024300\n(2) hs0 7E9#0447010401\n(3) hs0 7E8#024A01"
  s.adopt(analyze(log: obd), rawMode: false, log: obd, synthetic: true)
  precondition(s.diagnosticReport.contains("Stored 0 · Pending unknown · Permanent unknown"))
  precondition(s.diagnosticReport.contains("Stored unknown · Pending 1 · Permanent unknown"))
  precondition(s.sourceIndex.result("hs0 7E8") == "0 in reply")
  precondition(SourceIndex(inspectLog(log: obd, raw: true)).replyCounts.isEmpty)
  let monitor = MonitorControl()
  precondition(monitorCapture(serial: false, confirmed: false, control: monitor).log.isEmpty)
  monitor.stop()
  precondition(monitorCapture(serial: false, confirmed: true, control: monitor).log.isEmpty)
  precondition(monitor.drain().isEmpty)
  print(
    "Diagnostics · source grouping, availability masks, profile checks, report, CSV and stop guards passed"
  )
}
