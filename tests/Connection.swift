import AppKit
import Foundation
import ServiceManagement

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

// Keep login tests independent of the builder account's actual Login Items.
private final class LoginPeer {
  var status = SMAppService.Status.notRegistered
  var pending = false
  var fail = false
  var added = 0
  var removed = 0
  var item: RequestLoginItem {
    RequestLoginItem(status: { self.status }, register: {
      self.added += 1
      if self.fail { throw CocoaError(.fileWriteNoPermission) }
      self.status = self.pending ? .requiresApproval : .enabled
    }, unregister: {
      self.removed += 1
      if self.fail { throw CocoaError(.fileWriteNoPermission) }
      self.status = .notRegistered
    })
  }
}

@MainActor private func testLoginChoices() throws {
  let name = "rr-login-" + UUID().uuidString
  let defaults = UserDefaults(suiteName: name)!
  let root = URL(fileURLWithPath: "/tmp/" + name)
  try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
  defer {
    defaults.removePersistentDomain(forName: name)
    try? FileManager.default.removeItem(at: root)
  }
  let peer = LoginPeer()
  func launch() -> Session {
    let s = Session(loadLibrary: false, requestDefaults: UserDefaults(suiteName: name)!,
                    requestHome: root, loginItem: peer.item)
    s.restoreRequestAccess()
    return s
  }
  let s = launch()
  precondition(s.requestAccess == .off && !s.listening && peer.added == 0)
  s.setRequestAccess(.temporary)
  precondition(s.listening && s.requestAccess == .temporary && peer.added == 0)
  let busy = launch()
  busy.setRequestAccess(.remember)
  precondition(!busy.remembersRequests && !busy.listenerProblem.isEmpty && peer.added == 0)
  s.allowRequests(false)
  precondition(!launch().listening)
  peer.pending = true
  s.setRequestAccess(.remember)
  precondition(s.listening && s.loginProblem.contains("Allow RR") && peer.added == 1)
  peer.status = .enabled
  s.refreshLoginItem()
  precondition(s.loginProblem.isEmpty)
  let collision = launch()
  precondition(collision.remembersRequests && !collision.listening && !collision.listenerProblem.isEmpty)
  s.allowRequests(false)
  collision.retryListener()
  precondition(collision.listening && collision.listenerProblem.isEmpty && peer.added == 1)
  collision.allowRequests(false)
  peer.status = .notRegistered
  let reopened = launch()
  precondition(reopened.listening && reopened.canRetryLogin && peer.added == 1)
  peer.pending = false
  peer.fail = true
  reopened.updateLoginItem()
  precondition(reopened.listening && !reopened.loginProblem.isEmpty && reopened.canRetryLogin)
  peer.fail = false
  reopened.updateLoginItem()
  precondition(reopened.loginProblem.isEmpty && peer.status == .enabled)
  peer.fail = true
  reopened.setRequestAccess(.off)
  precondition(!reopened.listening && !reopened.remembersRequests && !reopened.loginProblem.isEmpty)
  precondition(!launch().listening)
  peer.fail = false
  reopened.updateLoginItem()
  precondition(peer.status == .notRegistered && reopened.loginProblem.isEmpty)
  peer.status = .enabled
  let removals = peer.removed
  reopened.setRequestAccess(.remember)
  reopened.setRequestAccess(.temporary)
  precondition(peer.removed == removals && reopened.listening && !reopened.remembersRequests)
  reopened.allowRequests(false)
  precondition(!launch().listening)
  print("Login choices · pending approval, disabled item, busy listener, recovery and revocation passed")
}

@MainActor func testRelay(
  linkOnly: Bool = false, boardOnly: Bool = false, identifyOnly: Bool = false, vin29Only: Bool = false, inspectionOnly: Bool = false,
  mediaOnly: Bool = false, timelineOnly: Bool = false, measurementsOnly: Bool = false,
  freezeOnly: Bool = false, calibrationOnly: Bool = false, emissionsOnly: Bool = false, readiness29Only: Bool = false, fault29Only: Bool = false, cal29Only: Bool = false, freeze29Only: Bool = false, ds2Only: Bool = false,
  telemetryOnly: Bool = false, telemetry29Only: Bool = false, addressOnly: Bool = false, moduleOnly: Bool = false
) throws {
  typealias Object = [String: Any]
  let fm = FileManager.default
  let root = URL(fileURLWithPath: "/tmp/rr-" + UUID().uuidString)
  try fm.createDirectory(at: root, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: root) }
  let suite = "rr-access-" + UUID().uuidString
  let defaults = UserDefaults(suiteName: suite)!
  defer { defaults.removePersistentDomain(forName: suite) }
  let login = LoginPeer()
  let s = Session(loadLibrary: false, requestDefaults: defaults, requestHome: root, loginItem: login.item)
  var responder = s
  if linkOnly {
    precondition(s.updateHold == nil)
    s.busy = true
    precondition(s.updateHold != nil)
    s.busy = false
    s.importing = true
    precondition(s.updateHold != nil)
    s.importing = false
    s.adapterActive = true
    precondition(s.updateHold != nil)
    s.adapterActive = false
    s.unsavedLog = "unsaved"
    precondition(s.updateHold != nil)
    s.unsavedLog = nil
    precondition(s.updateHold == nil)
  }
  let p = Process()
  let bundled = fm.currentDirectoryPath + "/out/RRDiagnostics.app/Contents/Helpers/rr-mcp"
  p.executableURL = URL(
    fileURLWithPath: ProcessInfo.processInfo.environment["RR_HELPER"] ?? bundled)
  if linkOnly {
    p.arguments = ["--app", "--usb"]
  } else if boardOnly {
    try Data().write(to: root.appendingPathComponent("rr-test-usb-peer"))
    p.executableURL = URL(fileURLWithPath: fm.currentDirectoryPath + "/out/usb_peer")
    p.arguments = ["--app", "--usb"]
  } else if let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] {
    let db = Sdd.open(path: path)
    precondition(db.problem().isEmpty)
    s.sdd = db
    p.arguments = ["--app", "--sdd", path]
  } else {
    p.arguments = ["--app"]
  }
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
      if (params["name"] as? String) == "check_connection" {
        for _ in 0..<200 {
          responder.tick()
          if poll(&fd, 1, 20) != 0 { break }
        }
      }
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
    precondition(result?["isError"] as? Bool != true, "Unexpected MCP error in \(tool) · \(text)")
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
    precondition(r.board == ["board", "adapter_check", "listen_29"].contains(action))
    precondition(r.listen29 == (action == "listen_29") && r.adapterCheck == (action == "adapter_check") && !s.busy && !s.adapterActive)
    precondition(r.vinSearch == (action == "identify") && r.inspection == (action == "inspection"))
    precondition(r.media == (action == "media") && r.timeline == (action == "timeline"))
    precondition(r.freeze == (action == "freeze"))
    precondition(r.calibration == (action == "calibration"))
    precondition(r.fault29 == (action == "fault29"))
    precondition(r.freeze29 == (action == "freeze29"))
    precondition(r.cal29 == (action == "cal29"))
    precondition(r.vin29 == (action == "vin29"))
    precondition(r.obd29 == (action == "obd29"))
    precondition(r.readiness29 == (action == "readiness29"))
    precondition(r.ds2 == (["body", "heater", "parking"].contains(action) ? action : ""))
    precondition(r.moduleRead == (["parts", "archive"].contains(action) ? action : ""))
    precondition(r.telemetry == (action == "telemetry"))
    precondition(r.telemetry29 == (action == "telemetry29"))
    precondition(r.address == (action == "address"))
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
  if !boardOnly && !linkOnly { _ = call("collect_usb", ["wait_seconds": 0], reject: true) }
  _ = call("request_session", ["action": "current"], reject: true)
  if linkOnly || boardOnly {
    precondition(call("check_connection")["status"] as? String == "unavailable")
  }
  s.allowRequests(true, home: root)
  precondition(s.listening)
  if linkOnly || boardOnly {
    let check = call("check_connection")
    precondition(check["status"] as? String == "ready" && check["usb_identification"] as? Bool == true)
    precondition(check["app_version"] as? String == check["helper_version"] as? String)
    if let version = ProcessInfo.processInfo.environment["RR_RELEASE_VERSION"] {
      precondition(check["helper_version"] as? String == version)
    }
    precondition(check["vehicle_verified"] as? Bool == false && s.request == nil && !s.adapterActive)
    waitFor("idle")
    print("Connection check · real Mac relay answered without a grant or USB request")
    if linkOnly {
      try testLoginChoices()
      s.setRequestAccess(.remember)
      precondition(login.added == 1 && s.listening)
      let sample = try String(contentsOfFile: "tests/sample.log", encoding: .utf8)
      s.adopt(analyze(log: sample), rawMode: false, log: sample, synthetic: true)
      let id = ask("current")
      s.share(id, revision: s.captureRevision)
      waitFor("ready")
      precondition(call("check_connection")["status"] as? String == "busy")
      s.allowRequests(false)
      waitFor("closed")
      precondition(call("check_connection")["status"] as? String == "unavailable")
      responder = Session(loadLibrary: false, requestDefaults: UserDefaults(suiteName: suite)!,
                          requestHome: root, loginItem: login.item)
      responder.restoreRequestAccess()
      precondition(responder.listening && responder.requestAccess == .remember && login.added == 1,
                   "Remember must reopen the listener without registering again")
      precondition(responder.request == nil && responder.capture == nil && !responder.adapterActive)
      precondition(call("check_connection")["status"] as? String == "ready")
      precondition(call("coverage")["operator_capture"] as? Bool == false)
      waitFor("closed")
      let next = call("request_session", ["action": "current"])
      for _ in 0..<100 where responder.request == nil {
        responder.tick()
        Thread.sleep(forTimeInterval: 0.01)
      }
      precondition(responder.request != nil && responder.request?.code == next["code"] as? String)
      precondition(!responder.canShare && !responder.adapterActive)
      responder.setRequestAccess(.off)
      waitFor("closed")
      precondition(login.removed == 1 && !responder.listening)
      precondition(call("check_connection")["status"] as? String == "unavailable")
      print("MCP · the same helper reconnected after app restart without restoring capture access")
      return
    }
  }
  _ = call("request_session", ["action": "survey", "year": 2008], reject: true)
  _ = call("request_session", ["action": "write"], reject: true)
  let fixture = try String(contentsOfFile: "tests/sample.log", encoding: .utf8)
  let survey = try String(contentsOfFile: "tests/survey.log", encoding: .utf8)
  func finish() {
    let until = Date().addingTimeInterval(5)
    while s.busy && until > Date() { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
    precondition(!s.busy)
  }
  if moduleOnly {
    let path = URL(fileURLWithPath: "tests/fixtures/archive.log")
    let archive = try String(contentsOf: path, encoding: .utf8)
    let parts = archive.split(separator: "\n").prefix(3).joined(separator: "\n") + "\n"
      + ["F111", "F191", "F112", "F113", "F188", "F124"].enumerated().map { i, id in
        "(1.0\(i)) hs0 18DAF110#0762\(id)54455331\n"
      }.joined()
    let source = "hs0 18DAF110"
    let blocked: Session.ModuleRunner = { _, _, _, _, _ in fatalError("Unauthorized read") }
    for action in ["parts", "archive"] {
      let body = action == "parts" ? parts : archive
      let fresh = annotateScan(log: body, note: "15 received frames", operation: action, year: 2008)
      let peer: Session.ModuleRunner = { log, route, kind, serial, _ in
        precondition(log == archive && route == source && kind == action && serial)
        return VehicleCapture(note: "Software peer", log: fresh)
      }
      func prepare() -> ReadApproval {
        s.page = .assistant
        s.transportSerial = true
        s.adopt(analyze(log: archive), rawMode: false, url: path, sourceText: archive)
        let id = ask(action)
        precondition(!s.canShare && s.requestedRead(id) == nil)
        s.share(id, revision: s.captureRevision)
        waitFor("waiting")
        s.focusSystem = source
        let checked = s.requestedRead(id)!
        precondition(s.stillCurrent(checked) && checked.referenceURL == path)
        precondition(checked.warning.contains(action == "parts" ? "F111" : "19 03"))
        precondition(s.reviewRead(action == "parts" ? .archive(source) : .parts(source), requestID: id) == nil)
        return checked
      }
      _ = call("request_session", ["action": action, "source": source], reject: true)
      let stale = prepare()
      s.focusSystem = "hs0 18DAF118"
      s.readModule(stale, run: blocked)
      precondition(!s.busy && !s.canShare)
      s.focusSystem = source
      s.transportSerial = false
      s.readModule(stale, run: blocked)
      s.transportSerial = true
      s.captureURL = root
      s.readModule(stale, run: blocked)
      s.decline(stale.requestID!)
      waitFor("closed")
      let cancel = prepare()
      s.readModule(stale, run: blocked)
      s.readModule(cancel, run: peer)
      s.decline(cancel.requestID!)
      precondition(s.stopping)
      finish()
      precondition(!s.canShare && s.activeRead == nil && !s.adapterActive)
      waitFor("closed")
      s.discardCapture()
      let wrong = prepare()
      s.readModule(wrong) { _, _, _, _, _ in
        VehicleCapture(note: "Software peer", log: fresh.replacingOccurrences(of: "2241313233343536", with: "2241313233343537"))
      }
      finish()
      precondition(!s.canShare && s.request == nil)
      waitFor("closed")
      s.discardCapture()
      let approved = prepare()
      s.readModule(approved, run: peer)
      finish()
      precondition(s.canShare && s.page == .assistant && !s.busy && s.unsavedLog == fresh)
      waitFor("waiting")
      _ = call("inspect_packets", ["offset": 0], reject: true)
      s.share(approved.requestID!, revision: approved.revision)
      waitFor("waiting")
      s.share(approved.requestID!, revision: s.captureRevision)
      waitFor("ready")
      let report = call("diagnose_session")
      precondition((report["scan_outcome"] as? Object)?["operation"] as? String == action)
      if action == "parts" { precondition((report["module_parts"] as? [Object])?.count == 6) }
      else { precondition(report["freeze_frame_count"] as? Int == 2) }
      s.discardCapture()
      waitFor("closed")
    }
    print("MCP module requests · parts and archive, consent, cancellation, VIN and sharing passed")
    return
  }
  if ds2Only {
    // All requests below use injected peers. No synthetic reference reaches a real adapter.
    let path = URL(fileURLWithPath: "tests/fixtures/body.jsonl")
    let sample = try String(contentsOf: path, encoding: .utf8)
    let body = sample.replacingOccurrences(of: "synthetic", with: "reference")
    let rows = body.split(separator: "\n")
    let heater = rows.prefix(8).joined(separator: "\n").replacingOccurrences(of: "BPM", with: "AHCM") + "\n" + """
    {"t":2.05,"dir":"rx","data":"ED08A00206080148"}
    {"t":3,"dir":"tx","data":"ED050402EE"}
    {"t":3.05,"dir":"rx","data":"ED08A0020B040048"}
    """
    let parking = rows.prefix(5).joined(separator: "\n").replacingOccurrences(of: "BPM", with: "PAM") + "\n" + """
    {"t":1,"dir":"tx","data":"ED050401ED"}
    {"t":1.05,"dir":"rx","data":"ED20A0000080\(String(repeating: "00", count: 25))ED"}
    {"t":2,"dir":"tx","data":"ED050402EE"}
    {"t":2.05,"dir":"rx","data":"ED20A000\(String(repeating: "00", count: 24))0040002D"}
    """
    let blocked: Session.DS2Runner = { _, _, _, _, _ in fatalError("Unauthorized DS2 read") }
    let diesel = s.profile
    s.transportSerial = true
    func open(_ log: String) {
      s.adopt(analyze(log: log), rawMode: false, url: path, sourceText: log)
    }
    func run(_ action: AdapterAction, _ id: UInt64, _ review: ConnectionApproval?, _ peer: @escaping Session.DS2Runner) {
      s.runAdapter(action, route: .hs29, serial: true, requestID: id, ds2Approval: review,
        describeAdapter: { "Software peer" }, runParking: action == .parking ? peer : blocked,
        runHeater: action == .heater ? peer : blocked, runBody: action == .body ? peer : blocked)
    }
    for (action, reference) in [(AdapterAction.body, body), (.heater, heater), (.parking, parking)] {
      let output = reference.replacingOccurrences(of: "reference", with: "recording")
      precondition(ds2ResultMatches(reference: reference, log: output, action: action.rawValue, year: 2008, engine: "3.6 TDV8"))
      let peer: Session.DS2Runner = { log, year, engine, serial, _ in
        precondition(log == reference && year == 2008 && engine == "3.6 TDV8" && serial)
        return VehicleCapture(note: "Software peer", log: output)
      }
      _ = call("request_session", ["action": action.rawValue, "log": reference], reject: true)
      open(sample)
      let id = ask(action.rawValue)
      precondition(s.request!.scanAction == action && ConnectionApproval.ds2(in: s) == nil)
      run(action, id, nil, blocked)
      precondition(!s.canShare && !s.busy && !s.adapterActive)
      open(reference)
      let stale = ConnectionApproval.ds2(in: s)!
      precondition(stale.currentScan(in: s, serial: true) == action)
      precondition(stale.confirmButton == "Read" && stale.prompt == action.label)
      for term in ["2008", "3.6 TDV8", "USB serial", "Expected ID reply ED0AA011223344556630", "Permitted reads", "ED0400E9"] {
        precondition(stale.detail.contains(term), term)
      }
      s.share(id, revision: s.captureRevision)
      waitFor("waiting")
      precondition(!s.canShare && s.requestedCapture == nil)
      run(action, id, nil, blocked)
      precondition(!s.busy)
      s.captureURL = root
      precondition(stale.currentScan(in: s, serial: true) == nil)
      s.captureURL = path
      s.transportSerial = false
      precondition(stale.currentScan(in: s, serial: true) == nil)
      s.transportSerial = true
      s.profile = s.options.first { $0.year == 2010 }!
      precondition(stale.currentScan(in: s, serial: true) == nil)
      s.profile = diesel
      open(reference)
      precondition(stale.currentScan(in: s, serial: true) == nil)
      run(action, id, stale, blocked)
      precondition(!s.busy)
      run(action, id, ConnectionApproval.ds2(in: s)!, peer)
      precondition(s.activeDS2 != nil && s.runningRequest(id))
      s.stopDS2()
      finish()
      waitFor("closed")
      precondition(!s.canShare && s.unsavedLog?.contains(#""origin":"incomplete""#) == true)
      s.discardCapture()

      open(reference)
      let changed = ask(action.rawValue)
      run(action, changed, ConnectionApproval.ds2(in: s)!, peer)
      open(sample)
      let replacement = s.captureRevision
      finish()
      waitFor("closed")
      precondition(!s.canShare && s.captureRevision == replacement && s.unsavedLog == nil)

      open(reference)
      let declined = ask(action.rawValue)
      run(action, declined, ConnectionApproval.ds2(in: s)!, peer)
      s.decline(declined)
      precondition(s.stopping)
      finish()
      waitFor("closed")
      precondition(!s.canShare && s.activeDS2 == nil)
      s.discardCapture()

      open(reference)
      let different = ask(action.rawValue)
      run(action, different, ConnectionApproval.ds2(in: s)!) { _, _, _, _, _ in
        VehicleCapture(note: "Different VIN", log: output.replacingOccurrences(of: "A123456", with: "A123457"))
      }
      finish()
      waitFor("closed")
      precondition(!s.canShare && s.requestedCapture == nil)
      s.discardCapture()

      open(reference)
      let failed = ask(action.rawValue)
      run(action, failed, ConnectionApproval.ds2(in: s)!) { _, _, _, _, _ in
        VehicleCapture(note: "USB close failed", log: output)
      }
      finish()
      waitFor("closed")
      precondition(!s.canShare && s.captureWarning != nil)
      s.discardCapture()

      open(reference)
      let fresh = ask(action.rawValue)
      let revision = s.captureRevision
      run(action, fresh, ConnectionApproval.ds2(in: s)!, peer)
      finish()
      waitFor("waiting")
      precondition(s.canShare && s.page == .reader && s.captureRevision != revision && s.unsavedLog == output)
      precondition(s.serialReview(action) == nil && ConnectionApproval.ds2(in: s) == nil)
      _ = call("inspect_packets", ["offset": 0], reject: true)
      s.share(fresh, revision: revision)
      waitFor("waiting")
      let grant = ConnectionApproval(id: fresh, code: s.request!.code, revision: s.captureRevision,
        scan: nil, profile: s.title, serial: true, detail: "Share snapshot")
      precondition(grant.currentShare(in: s, serial: true) && !grant.currentShare(in: s, serial: false))
      s.share(fresh, revision: s.captureRevision)
      waitFor("ready")
      let reply = call("diagnose_session")
      precondition((reply["app_session"] as? Object)?["action"] as? String == action.rawValue)
      precondition(reply["fault_count"] as? Int == 0)
      precondition(((reply["body_memory"] as? Object)?["module"] as? String == "BPM") == (action == .body))
      precondition((reply["heater_fault_candidates"] as? [Object])?.count == (action == .heater ? 2 : 0))
      precondition((reply["parking_aid_candidates"] as? [String])?.count == (action == .parking ? 3 : 0))
      s.transportSerial = false
      waitFor("closed")
      precondition(!grant.currentShare(in: s, serial: true))
      s.transportSerial = true
      s.discardCapture()
    }
    print("DS2 · three scoped reads, stop, stale reference, profile, cleanup, separate consent and revocation passed")
    return
  }
  if addressOnly {
    let action = AdapterAction.address
    let blocked: Session.SurveyRunner = { _, _, _, _ in fatalError("Unauthorized address scan") }
    let diesel = s.profile
    precondition(action.usesCAN && action.usesSurveyControl && !action.selectable)
    precondition(action.routes(year: 2006).isEmpty)
    for year: UInt16 in [2008, 2010] {
      let warning = action.warning(.hs29, serial: true, year: year)
      for term in ["PBM", "PCM", "22 F1 90", "19 02 AF", "11", "31", "No writes", "120", "USB serial"] {
        precondition(warning.contains(term))
      }
      precondition(!warning.contains("19 04"))
      for route in surveyRoutes(year: year) { precondition(warning.contains(route.requestId)) }
    }
    s.choose(s.options.first { $0.year == 2006 }!)
    s.runAdapter(action, route: .hs11, serial: false, runAddress: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.notice.isEmpty)
    s.choose(diesel)
    s.transportSerial = true
    let stop = SurveyControl()
    stop.stop()
    precondition(addressCapture(
      year: 2008, engine: diesel.engine, serial: true, confirmed: false, control: SurveyControl()
    ).log.isEmpty)
    precondition(addressCapture(
      year: 2008, engine: diesel.engine, serial: false, confirmed: true, control: stop
    ).log.isEmpty)

    let log = try String(contentsOfFile: "tests/fixtures/address.log", encoding: .utf8)
    let frames = log.split(separator: "\n").dropFirst().joined(separator: "\n") + "\n"
    let plan = action.routes(year: 2008)
    let markers = plan.enumerated().map { i, route in
      "\(i+1)/\(plan.count) · \(route.module) candidate · \(route.source)"
        + (route.module == "TCCM" ? "\nNo verified VIN here · skipped fault request" : "")
    }
    let note = "14 received frames\n" + markers.joined(separator: "\n") + String(repeating: "\nNo response in window", count: 29)
    let scan: Session.SurveyRunner = { year, engine, serial, _ in
      precondition(year == 2008 && engine == "3.6 TDV8" && serial)
      return VehicleCapture(note: note, log: frames)
    }
    let tagged = annotateScan(log: frames, note: note, operation: "address", year: 2008)
    precondition(addressLog(log: tagged) && addressLog(log: log) && !addressLog(log: survey))
    s.adopt(analyze(log: log), rawMode: false, synthetic: true, sourceText: log)
    let prior = s.captureRevision
    _ = call("request_session", ["action": "address", "source": "hs0 18DAF118"], reject: true)
    for name in ["survey", "inspection"] {
      let other = ask(name)
      s.runAdapter(action, route: .hs29, serial: true, requestID: other,
        runAddress: blocked, runInspection: blocked, runSurvey: blocked)
      precondition(!s.busy && !s.canShare)
      s.decline(other)
      waitFor("closed")
    }

    let id = ask("address")
    precondition(!s.canShare && s.request?.scanAction == action)
    let review = ConnectionApproval(
      id: id, code: s.request!.code, revision: prior, scan: action, profile: s.title, serial: true,
      detail: action.warning(.hs29, serial: true, year: 2008))
    precondition(review.currentScan(in: s, serial: true) == action)
    s.transportSerial = false
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.runAdapter(action, route: .hs29, serial: true, requestID: id, runAddress: blocked)
    precondition(!s.busy)
    s.transportSerial = true
    s.runAdapter(.survey, route: .hs29, serial: true, requestID: id, runSurvey: blocked)
    precondition(!s.busy)
    s.share(id, revision: prior)
    waitFor("waiting")
    s.runAdapter(action, route: .hs29, serial: true, requestID: id, runAddress: scan)
    precondition(s.activeSurvey != nil && s.surveyAction == action && s.runningRequest(id))
    s.decline(id)
    precondition(s.stopping)
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.operatorStop == true)
    let invalid = ask("address")
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.runAdapter(action, route: .hs29, serial: true, requestID: invalid, runAddress: blocked)
    precondition(!s.busy && s.unsavedLog != nil)
    s.discardCapture()
    s.runAdapter(action, route: .hs29, serial: true, requestID: invalid, runAddress: { _, _, _, _ in
      VehicleCapture(note: note + "\nCleanup incomplete", log: frames)
    })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.addressResults.isEmpty == true)
    precondition(!s.eligibleReferences && !s.cleanUDSSource("hs0 18DAF110"))
    s.discardCapture()

    let stale = ask("address")
    s.runAdapter(action, route: .hs29, serial: true, requestID: stale, runAddress: scan)
    finish()
    precondition(s.canShare)
    s.choose(s.options.first { $0.year == 2010 }!)
    waitFor("closed")
    precondition(!s.canShare)
    s.choose(diesel)
    s.discardCapture()

    let fresh = ask("address")
    s.runAdapter(action, route: .hs29, serial: true, requestID: fresh, runAddress: scan)
    finish()
    precondition(s.page == .systems && s.canShare && !s.adapterActive)
    let result = s.capture!
    precondition(result.addressResults.count == 20 && result.faults.count == 3)
    let report = s.diagnosticReport
    precondition(report.contains("5 of 20 returned fault lists · 3 without a matching VIN"))
    for entry in result.addressResults {
      precondition(report.contains(entry.evidence))
      if entry.noLocalVIN {
        precondition(s.sourceIndex.title(entry.source) == entry.source)
        precondition(!s.cleanUDSSource(entry.source))
      }
    }
    for term in ["Read skipped", "Read refused · 11", "No fault reply", "0 in reply", "VIN refused · 31", "VIN refused · 22"] {
      precondition(report.contains(term), term)
    }
    s.showRouteCoverage = true
    s.share(fresh, revision: prior)
    waitFor("waiting")
    _ = call("inspect_packets", ["offset": 0], reject: true)
    let grant = ConnectionApproval(
      id: fresh, code: s.request!.code, revision: s.captureRevision, scan: nil, profile: s.title,
      serial: true, detail: "Address scan")
    precondition(grant.currentShare(in: s, serial: true))
    precondition(!grant.currentShare(in: s, serial: false))
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let shared = call("diagnose_session")
    precondition((shared["address_results"] as? [Object])?.count == 20)
    precondition((shared["app_session"] as? Object)?["action"] as? String == "address")
    s.discardCapture()
    waitFor("closed")
    precondition(!s.showRouteCoverage && !s.canShare)
    print("Address scan · VIN coverage, separate approvals, stale grants and revocation passed")
    return
  }
  if telemetryOnly || telemetry29Only {
    let action: AdapterAction = telemetry29Only ? .telemetry29 : .monitor
    let route: CanRoute = telemetry29Only ? .hs29 : .hs11
    let name = telemetry29Only ? "telemetry29" : "telemetry"
    let file = telemetry29Only ? "telemetry29.log" : "obd-telemetry.log"
    let blocked: @Sendable (Bool, MonitorControl) -> VehicleCapture = { _, _ in
      fatalError("Unauthorized OBD recording")
    }
    func run(_ id: UInt64?, _ peer: @escaping @Sendable (Bool, MonitorControl) -> VehicleCapture) {
      s.runAdapter(action, route: route, serial: true, requestID: id,
        describeAdapter: { "Test peer" }, runTelemetry: telemetryOnly ? peer : blocked,
        runTelemetry29: telemetry29Only ? peer : blocked)
    }
    let log = try String(contentsOfFile: "tests/fixtures/" + file, encoding: .utf8)
    let frames = log.split(separator: "\n").dropFirst().joined(separator: "\n") + "\n"
    let polls = ["00"] + (0..<36).map { $0.isMultiple(of: 2) ? "0C" : "05" }
    let rows = polls.map { "7DF [01, \($0)] · 7E8 answered · 7E9 no decoded reply\n" }
    let note = telemetry29Only ? "38 received frames\n" : "37 received frames\n" + rows.joined()
    let read: @Sendable (Bool, MonitorControl) -> VehicleCapture = { serial, _ in
      precondition(serial)
      return VehicleCapture(note: note, log: frames)
    }
    let profile = s.profile
    let other = s.options.first { $0.year != profile.year }!
    let analysis = analyze(log: log)
    if telemetry29Only {
      precondition(telemetry29Log(log: log) && !telemetry29Log(log: survey))
      precondition(!telemetryLog(log: log) && !emissionsLog(log: log))
      let lines = SignalSeries.group(analysis.samples)
      precondition(analysis.packets.count == 38 && lines.count == 2)
      precondition(lines.allSatisfy { $0.values.count == 18 && $0.source == "hs0 18DAF110" })
      precondition(lines.first { $0.signal.hasPrefix("MAP") }?.values.map(\.value) == (150...167).map(Double.init))
      precondition(lines.first { $0.signal == "RPM" }?.values.map(\.value) == (0..<18).map { Double(1800 + 10 * $0) })
      precondition(ReadingWindow(analysis.samples) != nil)
      precondition(SignalSeries.csv(analysis.samples).split(separator: "\n").count == 37)
      precondition(telemetry29Capture(serial: false, confirmed: false, control: MonitorControl()).log.isEmpty)
      precondition(action.usesCAN && !action.usesSurveyControl && action.replacesSession)
      for selected in CanRoute.allCases {
        let warning = action.warning(selected, serial: true)
        precondition(warning.contains("HS · 29-bit") && warning.contains("18DB33F1"))
        precondition(warning.contains("36 requests including scale checks") && warning.contains("up to six mask reads"))
        precondition(warning.contains("MAP (4F)") && warning.contains("MAF (50)"))
        precondition(warning.contains("Recheck scales and masks") && warning.contains("No VIN query or writes"))
        precondition(!warning.contains("7DF") && !warning.contains("11-bit"))
        precondition(action.operation(selected) == name)
      }
    } else {
      precondition(telemetryLog(log: log) && !telemetryLog(log: survey) && !telemetry29Log(log: log))
      let warning = action.warning(.hs11, serial: true)
      precondition(warning.contains("37 Mode 01") && warning.contains("MAP (4F)") && warning.contains("MAF (50)"))
      precondition(analysis.samples.count == 36 && analysis.telemetrySources.count == 1)
      precondition(analysis.telemetrySources.first?.advertisedPids == ["0C", "05"])
      precondition(monitorCapture(serial: false, confirmed: false, control: MonitorControl()).log.isEmpty)
    }
    s.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
    let original = s.captureRevision
    let localReview = s.obdRecordingReview!
    precondition(localReview.action == action && localReview.route == route)
    s.monitorMode = telemetry29Only ? .obd11 : .obd29
    precondition(localReview != s.obdRecordingReview)
    s.monitorMode = telemetry29Only ? .obd29 : .obd11
    s.transportSerial = true
    precondition(localReview != s.obdRecordingReview)
    s.useSddMonitor = true
    precondition(s.obdRecordingReview == nil)
    _ = call("request_session", ["action": name, "pid": 12], reject: true)
    let wrong = ask(telemetry29Only ? "telemetry" : "freeze")
    run(wrong, blocked)
    precondition(!s.busy && !s.canShare)
    s.decline(wrong)
    waitFor("closed")

    let id = ask(name)
    let review = ConnectionApproval(
      id: id, code: s.request!.code, revision: original, scan: action, profile: s.title,
      serial: true, detail: action.warning(route, serial: true))
    precondition(review.currentScan(in: s, serial: true) == action)
    s.choose(other)
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.choose(profile)
    s.transportSerial = false
    precondition(review.currentScan(in: s, serial: true) == nil)
    run(id, blocked)
    precondition(!s.busy && !s.canShare && s.requestedCapture == nil && s.useSddMonitor)
    s.share(id, revision: original)
    waitFor("waiting")
    s.transportSerial = true
    run(id, read)
    precondition(s.activeMonitor != nil && s.activeMeasurement == nil && s.runningRequest(id))
    precondition(!s.useSddMonitor && s.page == .signals && !s.canShare)
    precondition(s.monitorMode.action == action && s.activeSurvey == nil)
    if telemetry29Only { s.pendingReadings = analysis.samples }
    s.stopMonitor()
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.operatorStop == true)
    precondition(s.activeMonitor == nil && !s.adapterActive)
    let interrupted = telemetry29Only ? "Read incomplete or unverified" : "Polling skipped, incomplete or unverified"
    precondition(s.diagnosticReport.contains(interrupted))
    if telemetry29Only {
      precondition(s.unverifiedMode01Read && s.capture?.samples.count == 18)
      precondition(s.capture?.samples == analysis.samples.filter { $0.signal == "RPM" })
    }
    let revoked = ask(name)
    precondition(review.currentScan(in: s, serial: true) == nil)
    run(revoked, blocked)
    precondition(!s.busy && s.unsavedLog != nil && s.obdRecordingReview == nil)
    s.discardCapture()
    run(id, blocked)
    precondition(!s.busy)
    run(revoked, read)
    s.decline(revoked)
    precondition(s.stopping)
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.operatorStop == true)
    s.discardCapture()

    let released = ask(name)
    run(released, read)
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    precondition(s.stopping)
    finish()
    precondition(!s.canShare && s.capture?.scanOutcome?.operatorStop == true)
    s.discardCapture()

    let stale = ask(name)
    run(stale, read)
    s.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
    let replaced = s.captureRevision
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.captureRevision == replaced && s.unsavedLog == nil)

    let short = ask(name)
    let partial = frames.split(separator: "\n").dropLast().joined(separator: "\n") + "\n"
    run(short, { _, _ in
      VehicleCapture(note: telemetry29Only ? "37 received frames" : "36 received frames\n" + rows.dropLast().joined(), log: partial)
    })
    s.pendingReadings = analysis.samples
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.telemetrySources.isEmpty == true)
    if !telemetry29Only { precondition(s.capture?.samples.count == 35) }
    precondition(s.unverifiedMode01Read)
    if telemetry29Only {
      precondition(s.capture?.samples.count == 18)
      precondition(s.capture?.samples == analysis.samples.filter { $0.signal == "RPM" })
    }
    s.discardCapture()
    let failed = ask(name)
    run(failed, { _, _ in
      VehicleCapture(note: note + "Cleanup uncertain", log: frames)
    })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.cleanupUncertain == true)
    s.discardCapture()

    let switched = ask(name)
    run(switched, read)
    finish()
    precondition(s.canShare)
    s.choose(other)
    waitFor("closed")
    precondition(!s.canShare)
    s.choose(profile)
    s.discardCapture()
    let changed = ask(name)
    run(changed, read)
    finish()
    precondition(s.canShare)
    s.transportSerial = false
    waitFor("closed")
    precondition(!s.canShare)
    s.discardCapture()
    s.transportSerial = true
    let fresh = ask(name)
    // Local recordings are independent of a waiting client, even with an identical log.
    run(nil, read)
    finish()
    precondition(!s.unverifiedMode01Read)
    precondition(!s.canShare && (telemetry29Only ? s.completeMode01Read : s.capture?.telemetrySources.count == 1))
    s.discardCapture()
    run(fresh, read)
    // Inject the same readings the hardware MonitorControl would deliver on its ticks.
    s.pendingReadings = analysis.samples
    finish()
    waitFor("waiting")
    precondition(s.canShare && s.captureRevision != original && s.page == .signals)
    precondition(s.capture?.samples == analysis.samples && s.activeMonitor == nil)
    if telemetry29Only {
      precondition(s.diagnosticReport.contains("36 readings · Support masks rechecked"))
      precondition(s.diagnosticReport.contains("MAP kPa (default scale)"))
      precondition(s.diagnosticReport.contains("hs0 18DAF110   RPM"))
    } else {
      precondition(s.diagnosticReport.contains("hs0 7E8 · Support mask 08100000"))
      precondition(s.diagnosticReport.contains("36 requested · 36 answered · 0 missing"))
    }
    _ = call("inspect_packets", ["offset": 0], reject: true)
    let share = ConnectionApproval(
      id: fresh, code: s.request!.code, revision: s.captureRevision, scan: nil, profile: s.title,
      serial: true, detail: "Share snapshot")
    precondition(share.currentShare(in: s, serial: true))
    precondition(!share.currentShare(in: s, serial: false))
    s.share(fresh, revision: original)
    waitFor("waiting")
    s.example = true
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let reply = call("diagnose_session")
    precondition((reply["app_session"] as? Object)?["action"] as? String == name)
    if telemetry29Only {
      let telemetry = reply["telemetry29"] as! Object
      precondition((telemetry["samples"] as? [Object])?.count == 36 && reply["obd29"] == nil)
    } else {
      let telemetry = reply["obd_telemetry"] as! Object
      precondition(telemetry["windows"] as? Int == 36 && (telemetry["samples"] as? [Object])?.count == 36)
      precondition((telemetry["sources"] as? [Object])?.first?["mask"] as? String == "08100000")
    }
    s.discardCapture()
    waitFor("closed")
    precondition(!share.currentShare(in: s, serial: true))
    print(name + " · Mac review, stop, stale grants, partial logs, second approval and revocation passed")
    return
  }
  if calibrationOnly || emissionsOnly || readiness29Only || fault29Only || cal29Only || freeze29Only {
    let action: AdapterAction
    if readiness29Only { action = .readiness29 }
    else if freeze29Only { action = .freeze29 }
    else if cal29Only { action = .cal29 }
    else if fault29Only { action = .fault29 }
    else { action = emissionsOnly ? .obd29 : .calibration }
    let name = action.rawValue
    let file = calibrationOnly ? "obd-calibration.log" : name + ".log"
    let blocked: @Sendable (Bool, SurveyControl) -> VehicleCapture = { _, _ in
      fatalError("Unauthorized emissions request")
    }
    let log = try String(contentsOfFile: "tests/fixtures/\(file)", encoding: .utf8)
    let frames = log.split(separator: "\n").dropFirst().joined(separator: "\n") + "\n"
    let note = "\(frames.split(separator: "\n").count) received frames"
    let read: @Sendable (Bool, SurveyControl) -> VehicleCapture = { serial, _ in
      precondition(serial)
      return VehicleCapture(note: note, log: frames)
    }
    typealias Read = @Sendable (Bool, SurveyControl) -> VehicleCapture
    func start(_ request: UInt64, _ runner: @escaping Read) {
      s.runAdapter(action, route: .hs11, serial: true, requestID: request, describeAdapter: { "" },
        runCalibration: calibrationOnly ? runner : blocked, runEmissions: emissionsOnly ? runner : blocked,
        runReadiness29: readiness29Only ? runner : blocked,
        runFault29: fault29Only ? runner : blocked, runCal29: cal29Only ? runner : blocked,
        runFreeze29: freeze29Only ? runner : blocked)
    }
    if readiness29Only {
      precondition(readiness29Log(log: log) && !readiness29Log(log: survey) && !emissionsLog(log: log))
      for serial in [false, true] {
        precondition(readiness29Capture(serial: serial, confirmed: false, control: SurveyControl()).log.isEmpty)
        let stopped = SurveyControl()
        stopped.stop()
        precondition(readiness29Capture(serial: serial, confirmed: true, control: stopped).log.isEmpty)
      }
    } else if freeze29Only {
      precondition(freeze29Capture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
      precondition(freeze29Log(log: log) && !freeze29Log(log: survey) && !freezeLog(log: log))
    } else if cal29Only {
      precondition(cal29Capture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
      precondition(cal29Log(log: log) && !cal29Log(log: survey) && !calibrationLog(log: log))
    } else if fault29Only {
      precondition(fault29Capture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
      precondition(fault29Log(log: log) && !fault29Log(log: survey) && !emissionsLog(log: log))
      let corrupt = log.replacingOccurrences(of: "210101", with: "220101")
      s.adopt(analyze(log: corrupt), rawMode: false, synthetic: true, sourceText: corrupt)
      precondition(s.fault29Coverage == Session.fault29Incomplete)
      s.adopt(analyze(log: log), rawMode: true, synthetic: true, sourceText: log)
      precondition(s.fault29Coverage == nil)
    } else if emissionsOnly {
      precondition(emissionsCapture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
      precondition(emissionsLog(log: log) && !emissionsLog(log: survey))
    } else {
      precondition(calibrationCapture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
      precondition(calibrationLog(log: log) && !calibrationLog(log: survey) && !cal29Log(log: log))
    }
    s.adopt(analyze(log: log), rawMode: false, synthetic: true, sourceText: log)
    let prior = s.captureRevision
    s.transportSerial = true
    _ = call("request_session", ["action": name, "pid": 4], reject: true)
    let wrong = ask(cal29Only ? "calibration" : calibrationOnly ? "cal29" : (fault29Only || readiness29Only) ? "obd29" : "freeze")
    start(wrong, blocked)
    precondition(!s.busy && !s.canShare)
    s.decline(wrong)
    waitFor("closed")

    let id = ask(name)
    let review = ConnectionApproval(
      id: id, code: s.request!.code, revision: prior, scan: action, profile: s.title,
      serial: true, detail: action.warning(.hs29, serial: true))
    precondition(review.currentScan(in: s, serial: true) == action)
    precondition(!s.canShare && s.requestedCapture == nil)
    s.share(id, revision: prior)
    waitFor("waiting")
    s.transportSerial = false
    precondition(review.currentScan(in: s, serial: true) == nil)
    start(id, blocked)
    precondition(!s.busy)
    s.transportSerial = true
    start(id, read)
    precondition(s.activeSurvey != nil && s.surveyAction == action && s.runningRequest(id))
    s.stopSurvey()
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.operatorStop == true)
    precondition(s.capture?.calibrations.isEmpty == true && s.activeSurvey == nil && !s.adapterActive)

    let bad = ask(name)
    start(bad, blocked)
    precondition(!s.busy && s.unsavedLog != nil)
    s.discardCapture()
    start(id, blocked)
    precondition(!s.busy)
    start(bad, { _, _ in
      VehicleCapture(note: note + "\nCleanup uncertain", log: frames)
    })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.cleanupUncertain == true)
    s.discardCapture()

    let stale = ask(name)
    start(stale, read)
    s.adopt(analyze(log: survey), rawMode: false, synthetic: true, sourceText: survey)
    let replacement = s.captureRevision
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.captureRevision == replacement && s.unsavedLog == nil)

    let fresh = ask(name)
    start(fresh, read)
    finish()
    waitFor("waiting")
    precondition(s.canShare && s.captureRevision != replacement && s.page == (fault29Only || freeze29Only ? .faults : emissionsOnly ? .signals : .reader))
    precondition(s.activeSurvey == nil)
    if readiness29Only {
      precondition(s.capture?.isReadinessRead == true && s.capture?.readiness.count == 2)
      precondition(s.diagnosticReport.contains("Since clear · Particulate filter · incomplete"))
    } else if freeze29Only {
      precondition(s.capture?.obdFrames.first?.linkedCode == "P0234" && s.capture?.samples.isEmpty == true)
      precondition(s.diagnosticReport.contains("Stored · RPM · 1800"))
    } else if cal29Only {
      precondition(s.capture?.calibrations.count == 2 && s.capture?.scanOutcome?.operation == name)
      precondition(s.diagnosticReport.contains("Mode 09 · 29-bit"))
      precondition(s.diagnosticReport.contains("CALID  DEMO-GEARBOX · CVN  00001234"))
    } else if fault29Only {
      let expected = "hs0 18DAF110 · Stored 3 · Pending 1 · Permanent 1\nhs0 18DAF118 · Stored 0 · Pending 0 · Permanent unavailable"
      precondition(s.capture?.faults.count == 5 && s.fault29Coverage == expected)
      precondition(s.capture?.faults.map(\.listTitle) == [
        "P0299  ·  Stored", "P0234  ·  Stored", "P0101  ·  Stored",
        "P0299  ·  Pending", "P0234  ·  Permanent"
      ])
      precondition(s.diagnosticReport.contains(expected) && s.diagnosticReport.contains(Session.fault29Scope))
    } else if emissionsOnly {
      precondition(s.capture?.samples.count == 7 && s.capture?.responders.count == 2)
      precondition(s.capture?.samples.filter { $0.signal.contains("default scale") }.count == 2)
      precondition(s.completeMode01Read && s.monitorMode == .obd29)
      precondition(s.diagnosticReport.contains("7 readings · Support masks rechecked"))
      precondition(s.diagnosticReport.contains("MAF g/s (default scale)"))
    } else { precondition(s.capture?.calibrations.count == 2) }
    _ = call("inspect_packets", ["offset": 0], reject: true)
    let share = ConnectionApproval(
      id: fresh, code: s.request!.code, revision: s.captureRevision, scan: nil, profile: s.title,
      serial: true, detail: "Share snapshot")
    precondition(share.currentShare(in: s, serial: true))
    precondition(!share.currentShare(in: s, serial: false))
    s.share(fresh, revision: replacement)
    waitFor("waiting")
    s.example = true
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let reply = call("diagnose_session")
    precondition((reply["app_session"] as? Object)?["action"] as? String == name)
    if readiness29Only {
      let data = reply["readiness29"] as! Object
      let sources = data["sources"] as! [Object]
      precondition(sources.count == 2 && reply["obd29"] == nil)
      precondition(sources.first { $0["source"] as? String == "hs0 18DAF110" }?["mil"] as? Bool == true)
    } else if freeze29Only {
      precondition((reply["obd_frames"] as? [Object])?.first?["code"] as? String == "P0234")
    } else if fault29Only {
      let data = reply["fault29"] as! Object
      let sources = data["sources"] as! Object
      let first = sources["hs0 18DAF110"] as! Object
      let other = sources["hs0 18DAF118"] as! Object
      precondition(first["stored"] as? Int == 3 && first["pending"] as? Int == 1)
      precondition(other["pending"] as? Int == 0 && other["permanent"] is NSNull)
      precondition(reply["obd29"] == nil)
    } else if emissionsOnly {
      let data = reply["obd29"] as! Object
      let samples = data["samples"] as! [Object]
      precondition(samples.count == 7)
    } else {
      let rows = reply["calibrations"] as! [Object]
      let source = rows.first { $0["source"] as? String == (cal29Only ? "hs0 18DAF118" : "hs0 7E9") }
      precondition(rows.count == 2 && source?["cvns"] as? [String] == ["00001234"])
    }
    precondition(reply["fault_count"] as? Int == (fault29Only ? 5 : 0))
    s.discardCapture()
    precondition(s.fault29Coverage == nil)
    waitFor("closed")
    precondition(!share.currentShare(in: s, serial: true))
    print("\(name) · separate approval, transport, stop, stale scan, report sharing and revocation passed")
    return
  }
  if freezeOnly {
    let action = AdapterAction.freeze
    let blocked: @Sendable (Bool, SurveyControl) -> VehicleCapture = { _, _ in
      fatalError("Unauthorized freeze frame request")
    }
    let log = try String(contentsOfFile: "tests/fixtures/obd-freeze.log", encoding: .utf8)
    let frames = log.split(separator: "\n").dropFirst().joined(separator: "\n") + "\n"
    let note = "9 received frames\n" + String(repeating: "7E9 no decoded reply\n", count: 9)
    let read: @Sendable (Bool, SurveyControl) -> VehicleCapture = { serial, _ in
      precondition(serial)
      return VehicleCapture(note: note, log: frames)
    }
    let profile = s.profile
    let other = s.options.first { $0.year != profile.year }!
    precondition(action.usesSurveyControl && !action.scansModules)
    precondition(freezeCapture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
    precondition(freezeLog(log: log) && !freezeLog(log: survey))
    s.adopt(analyze(log: log), rawMode: false, synthetic: true, sourceText: log)
    let original = s.captureRevision
    _ = call("request_session", ["action": "freeze", "pid": 12], reject: true)
    let wrong = ask("inspection")
    s.runAdapter(action, route: .hs11, serial: true, requestID: wrong, runFreeze: blocked)
    precondition(!s.busy && !s.canShare)
    s.decline(wrong)
    waitFor("closed")

    let id = ask("freeze")
    let review = ConnectionApproval(
      id: id, code: s.request!.code, revision: original, scan: action, profile: s.title,
      serial: true, detail: action.warning(.hs29, serial: true))
    precondition(review.currentScan(in: s, serial: true) == action)
    precondition(review.currentScan(in: s, serial: false) == nil)
    s.choose(other)
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.choose(profile)
    precondition(!s.canShare && s.requestedCapture == nil)
    s.share(id, revision: original)
    waitFor("waiting")
    s.runAdapter(action, route: .hs11, serial: true, requestID: id, runFreeze: read)
    precondition(s.activeSurvey != nil && s.surveyAction == action && s.runningRequest(id))
    s.stopSurvey()
    precondition(s.stopping)
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.operatorStop == true)
    precondition(s.activeSurvey == nil && !s.adapterActive)
    let bad = ask("freeze")
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.runAdapter(action, route: .hs11, serial: true, requestID: bad, runFreeze: blocked)
    precondition(!s.busy && s.unsavedLog != nil)
    s.discardCapture()
    s.runAdapter(action, route: .hs11, serial: true, requestID: id, runFreeze: blocked)
    precondition(!s.busy)
    s.runAdapter(action, route: .hs11, serial: true, requestID: bad, runFreeze: { _, _ in
      VehicleCapture(note: note + "Cleanup uncertain", log: frames)
    })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.capture?.scanOutcome?.cleanupUncertain == true)
    s.discardCapture()
    let fresh = ask("freeze")
    s.runAdapter(action, route: .hs11, serial: true, requestID: fresh, runFreeze: read)
    finish()
    waitFor("waiting")
    precondition(s.canShare && s.captureRevision != original && s.page == .reader)
    precondition(s.capture?.obdFrames.first?.linkedCode == "P0234" && s.activeSurvey == nil)
    _ = call("inspect_packets", ["offset": 0], reject: true)
    let share = ConnectionApproval(
      id: fresh, code: s.request!.code, revision: s.captureRevision, scan: nil, profile: s.title,
      serial: true, detail: "Share snapshot")
    precondition(share.currentShare(in: s, serial: true))
    precondition(!share.currentShare(in: s, serial: false))
    s.choose(other)
    precondition(!share.currentShare(in: s, serial: true))
    s.choose(profile)
    s.share(fresh, revision: original)
    waitFor("waiting")
    s.example = true
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let reply = call("diagnose_session")
    precondition((reply["app_session"] as? Object)?["action"] as? String == "freeze")
    precondition((reply["obd_frames"] as? [Object])?.first?["code"] as? String == "P0234")
    precondition(reply["fault_count"] as? Int == 0)
    s.discardCapture()
    waitFor("closed")
    precondition(!share.currentShare(in: s, serial: true))
    print("OBD · Mac read approval, stop, cleanup failure, second approval and revocation passed")
    return
  }
  if timelineOnly {
    for client in Client.allCases {
      let prompt = Connection(client: client, helper: bundled, args: ["--app"]).timelinePrompt
      for term in ["isolated bench", "action timeline", "sharing approvals", "raw_can", "diagnose_session",
        "from_seconds", "to_seconds", "action release"] {
        precondition(prompt.contains(term))
      }
      precondition(!prompt.contains("action board") && !prompt.contains("action current"))
      precondition(prompt.contains("mcp_call") == (client == .persist))
      precondition(prompt.contains("rr-diagnostics-persist") == (client == .persist))
    }
    let blocked: Session.TimelineRunner = { _, _, _, _ in fatalError("Unauthorized recording") }
    _ = call("request_session", ["action": "timeline", "seconds": 180], reject: true)
    _ = call("request_session", ["action": "timeline", "serial": true], reject: true)
    _ = call("request_session", ["action": "timeline", "folder": root.path], reject: true)
    s.adopt(analyze(log: survey), rawMode: false, synthetic: true, sourceText: survey)
    let old = s.captureRevision
    let current = ask("current")
    precondition(s.canShare && s.timelineStart(current) == nil)
    s.decline(current)
    waitFor("closed")

    let id = ask("timeline")
    precondition(!s.canShare && s.requestedCapture == nil && s.request?.scanAction == nil)
    s.share(id, revision: old)
    waitFor("waiting")
    s.runAdapter(.survey, route: .ms11, serial: true, requestID: id,
      runSurvey: { _, _, _, _ in fatalError("Timeline request approved a scan") })
    precondition(!s.busy && !s.notice.isEmpty)
    s.timelineSeconds = 120
    precondition(s.timelineStart(id) == nil)
    for seconds: UInt16 in [15, 60, 180] {
      s.timelineSeconds = seconds
      let review = s.timelineStart(id)!
      precondition(review.seconds == seconds && !review.serial && review.revision == old)
      for term in ["\(seconds) seconds", "Direct USB", "6/14", "3/11", "500 kbit/s", "125 kbit/s",
        "No diagnostic messages", "electrical silence", "Isolated bench", "second approval"] {
        precondition(review.warning.contains(term))
      }
    }
    let approved = s.timelineStart(id)!
    s.recordBoth(serial: false, approved: approved, chooseFolder: { nil }, run: blocked)
    s.recordBoth(serial: false, approved: approved, chooseFolder: {
      s.timelineSeconds = 15
      return root
    }, run: blocked)
    s.timelineSeconds = approved.seconds
    s.recordBoth(serial: false, approved: approved, chooseFolder: {
      s.transportSerial = true
      return root
    }, run: blocked)
    precondition(!s.busy && s.timelineStart(id)!.warning.contains("USB serial"))
    s.transportSerial = false
    s.recordBoth(serial: false, approved: approved, chooseFolder: {
      s.decline(id)
      return root
    }, run: blocked)
    waitFor("closed")
    let next = ask("timeline")
    s.recordBoth(serial: false, approved: approved,
      chooseFolder: { fatalError("Old approval reused") }, run: blocked)
    precondition(!s.busy && s.captureRevision == old)
    s.recordBoth(serial: false, approved: s.timelineStart(next)!, chooseFolder: {
      s.discardCapture()
      return root
    }, run: blocked)
    waitFor("closed")
    s.adopt(analyze(log: survey), rawMode: false, log: survey)
    let untouched = s.captureRevision
    s.transportSerial = true
    let fake: Session.TimelineRunner = { path, seconds, serial, control in
      precondition(path.contains("/RR-") && seconds == 180 && serial)
      precondition(!control.enableReview(id: 99))
      return "Test recording"
    }
    let cancelled = ask("timeline")
    s.recordBoth(serial: true, approved: s.timelineStart(cancelled)!, chooseFolder: { root },
      run: fake, delivery: { _ in fatalError("Released request received a recording") })
    precondition(s.runningRequest(cancelled) && s.activeTimeline != nil)
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    precondition(s.stopping)
    finish()
    precondition(!s.stopping && s.activeTimeline == nil && s.timelineShare == nil)

    let failed = ask("timeline")
    s.recordBoth(serial: true, approved: s.timelineStart(failed)!, chooseFolder: { root }, run: fake)
    finish()
    waitFor("closed")
    precondition(s.timelineShare == nil && s.notice.contains("No recording"))

    let info = TimelineInfo(hs: 120000, ms: 31000, marks: 3, elapsedMs: 135000, clips: 2, status: "stopped")
    var grants: [UInt64] = []
    func recorded() -> TimelineShare {
      let request = ask("timeline")
      s.recordBoth(serial: true, approved: s.timelineStart(request)!, chooseFolder: { root },
        run: fake, delivery: { _ in (info, { _, id in grants.append(id); return true }) })
      finish()
      waitFor("waiting")
      precondition(!s.canShare && s.timelineStart(request) == nil)
      precondition(s.captureRevision == untouched && s.unsavedLog == survey && !s.raw)
      precondition(s.timelineShare?.start.id == request && s.timelineShare?.info.status == "stopped")
      return s.timelineShare!
    }
    let stale = recorded()
    precondition(grants.isEmpty)
    s.decline(stale.start.id)
    waitFor("closed")
    precondition(s.timelineShare == nil)
    let result = recorded()
    for term in ["HS 120000", "MS 31000", "3 markers", "2 clips", "VIN", "provider", "all raw CAN"] {
      precondition(result.warning.contains(term))
    }
    s.shareTimeline(stale)
    s.shareTimeline(TimelineShare(start: result.start, info: info, folder: result.folder))
    precondition(grants.isEmpty)
    s.shareTimeline(result)
    s.shareTimeline(result)
    precondition(grants == [result.start.id] && s.timelineShare == nil)
    // Only the delivery closure is mocked. The real helper received no bytes.
    waitFor("waiting")
    s.decline(result.start.id)
    waitFor("closed")
    let revoked = recorded()
    s.allowRequests(false)
    s.shareTimeline(revoked)
    precondition(s.timelineShare == nil && grants.count == 1)
    print("Dual CAN · local approval, folder checks, recording cancellation and isolated sharing passed")
    return
  }
  if mediaOnly {
    let action = AdapterAction.media
    let blocked: Session.SurveyRunner = { _, _, _, _ in fatalError("Unauthorized media scan") }
    let early = s.profile
    precondition(action.replacesSession && action.scansModules && !action.selectable)
    for year: UInt16 in [2002, 2008, 2009, 2013] {
      precondition(action.routes(year: year).isEmpty)
      precondition(action.warning(.ms11, year: year) == action.unsupportedYear)
    }
    s.runAdapter(action, route: .ms11, serial: true,
      runInspection: blocked, runMedia: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.adapterActive && s.notice == action.unsupportedYear)
    s.notice = ""
    let late = s.options.first { $0.year == 2010 && $0.engine == early.engine }!
    s.choose(late)
    for year: UInt16 in [2010, 2011, 2012] {
      let warning = action.warning(.hs29, serial: true, year: year)
      for term in ["ACM", "MS-CAN", "11-bit", "125 kbit/s", "3/11", "USB serial",
        "22 F1 90", "19 02 AF", "ISO-TP", "optical ring"] {
        precondition(warning.contains(term))
      }
      precondition(!warning.contains("6/14") && !warning.contains("19 04"))
      let routes = action.routes(year: year)
      precondition(routes.count == 11 && routes.first?.module == "ACM")
      for r in routes {
        precondition(warning.contains(r.module + " " + r.requestId + "→" + String(r.source.suffix(3))))
      }
    }
    let direct = s.adapterReview(action, route: .ms11)
    precondition(direct.warning.contains("3.6 TDV8") && direct.warning.contains("Direct USB"))
    s.transportSerial = true
    precondition(direct != s.adapterReview(action, route: .ms11))
    precondition(
      mediaCapture(year: late.year, engine: late.engine, serial: true, confirmed: false,
        control: SurveyControl()).log.isEmpty)
    s.adopt(analyze(log: survey), rawMode: false, synthetic: true, sourceText: survey)
    let old = s.captureRevision
    _ = call("request_session", ["action": "media", "address": 0x7A4], reject: true)
    let other = ask("inspection")
    s.runAdapter(action, route: .ms11, serial: true, requestID: other,
      runInspection: blocked, runMedia: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.canShare)
    s.decline(other)
    waitFor("closed")

    let id = ask("media")
    precondition(s.request?.scanAction == action && !s.canShare && s.requestedCapture == nil)
    let review = ConnectionApproval(
      id: id, code: s.request!.code, revision: old, scan: action, profile: s.title,
      serial: true, detail: action.warning(.ms11, serial: true, year: late.year))
    precondition(review.currentScan(in: s, serial: true) == action)
    precondition(review.currentScan(in: s, serial: false) == nil)
    s.choose(early)
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.choose(late)
    s.share(id, revision: old)
    waitFor("waiting")
    s.runAdapter(.survey, route: .ms11, serial: true, requestID: id,
      runInspection: blocked, runMedia: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.canShare)
    let log = try String(contentsOfFile: "tests/fixtures/media.log", encoding: .utf8)
    let frames = log.split(separator: "\n").filter { $0.first == "(" }.joined(separator: "\n") + "\n"
    let scan: Session.SurveyRunner = { year, engine, serial, _ in
      precondition(year == 2010 && engine == "3.6 TDV8" && serial)
      return VehicleCapture(note: "\(frames.split(separator: "\n").count) received frames", log: frames)
    }
    s.runAdapter(action, route: .hs29, serial: true, requestID: id,
      runInspection: blocked, runMedia: scan, runSurvey: blocked)
    precondition(s.runningRequest(id) && s.surveyAction == action && s.activeSurvey != nil)
    s.decline(id)
    precondition(s.stopping)
    finish()
    waitFor("closed")
    precondition(s.capture?.scanOutcome?.operatorStop == true && !s.canShare)
    let fresh = ask("media")
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.runAdapter(action, route: .ms11, serial: true, requestID: fresh,
      runInspection: blocked, runMedia: blocked, runSurvey: blocked)
    precondition(!s.busy && s.unsavedLog != nil)
    s.discardCapture()
    s.runAdapter(action, route: .ms11, serial: true, requestID: fresh,
      runInspection: blocked, runMedia: scan, runSurvey: blocked)
    finish()
    precondition(s.canShare && s.page == .reader && s.captureRevision != old)
    precondition(s.capture?.scanOutcome?.operation == "media")
    precondition(s.sourceIndex.title("ms0 7AC") == "Audio amplifier")
    precondition(s.sourceIndex.result("ms0 7AC") == "1 record")
    precondition(s.sourceIndex.result("ms0 72F") == "0 in reply")
    precondition(s.sourceIndex.result("ms0 7D8") == "Negative")
    precondition(s.sourceIndex.uds["ms0 7D8"]?.moduleCandidate == nil)
    precondition(s.recordedRoutes.count == 11 && s.recordedRoutes.allSatisfy { $0.source.hasPrefix("ms0 ") })
    precondition(s.recordedRoutes.filter { s.sourceIndex.uds[$0.source] == nil }.count == 8)
    precondition(s.diagnosticReport.contains("Optical ring status unknown"))
    precondition(!s.diagnosticReport.contains("PCM   hs0"))
    waitFor("waiting")
    _ = call("inspect_packets", ["offset": 0], reject: true)
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let result = call("diagnose_session")
    precondition((result["scan_outcome"] as? Object)?["operation"] as? String == "media")
    precondition((result["app_session"] as? Object)?["action"] as? String == "media")
    precondition(result["fault_count"] as? Int == 1)
    s.discardCapture()
    waitFor("closed")
    print("Media scan · profile, approval, cancellation, sharing and report passed")
    return
  }
  if inspectionOnly {
    let action = AdapterAction.inspection
    let blocked: Session.SurveyRunner = { _, _, _, _ in fatalError("Unauthorized scan") }
    precondition(action.replacesSession && action.scansModules && !action.selectable)
    precondition(!AdapterAction.survey.detail.contains("19 04"))
    let original = s.adapterReview(action, route: .hs11)
    for term in [
      "2008", "3.6 TDV8", "22 F1 90", "19 02 AF", "19 03", "19 04",
      "F111 F191 F112 F113 F188 F124", "32", "64", "180", "No clearing", "Direct USB",
    ] {
      precondition(original.warning.contains(term))
    }
    for year: UInt16 in [2008, 2010] {
      let warning = action.warning(.hs29, serial: true, year: year)
      precondition(warning.contains("USB serial"))
      for route in surveyRoutes(year: year) { precondition(warning.contains(route.requestId)) }
    }
    let diesel = s.profile
    s.transportSerial = true
    precondition(s.adapterReview(action, route: .hs11) != original)
    s.transportSerial = false
    s.choose(s.options.first { $0.year == 2008 && $0.engine != diesel.engine }!)
    precondition(s.adapterReview(action, route: .hs11) != original)
    s.choose(s.options.first { $0.year == 2006 }!)
    s.runAdapter(action, route: .hs11, serial: false, runInspection: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.notice.isEmpty)
    s.choose(diesel)
    s.notice = ""
    precondition(
      inspectionCapture(
        year: 2008, engine: diesel.engine, serial: true, confirmed: false, control: SurveyControl()
      ).log.isEmpty)
    let stop = SurveyControl()
    stop.stop()
    precondition(
      inspectionCapture(
        year: 2008, engine: diesel.engine, serial: false, confirmed: true, control: stop
      ).log.isEmpty)

    // Granting a previous recording cannot supply any part of a detailed scan.
    s.adopt(analyze(log: fixture), rawMode: false, synthetic: true, sourceText: fixture)
    let prior = ask("current")
    let old = s.captureRevision
    precondition(s.adapterReview(action, route: .hs11) != original)
    s.share(prior, revision: old)
    waitFor("ready")
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    _ = call("request_session", ["action": "inspection", "address": 0x7E0], reject: true)
    let fast = ask("survey")
    s.runAdapter(action, route: .hs29, serial: false, requestID: fast,
      runInspection: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.canShare)
    s.decline(fast)
    waitFor("closed")
    let request = ask("inspection")
    precondition(s.request?.scanAction == action && !s.canShare && s.requestedCapture == nil)
    let review = ConnectionApproval(
      id: request, code: s.request!.code, revision: old, scan: action, profile: s.title,
      serial: true, detail: action.warning(.hs29, serial: true, year: s.profile.year))
    precondition(review.currentScan(in: s, serial: true) == action)
    precondition(review.currentScan(in: s, serial: false) == nil)
    s.choose(s.options.first { $0.year == 2010 }!)
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.choose(diesel)
    s.share(request, revision: old)
    waitFor("waiting")
    s.runAdapter(.survey, route: .hs29, serial: false, requestID: request,
      runInspection: blocked, runSurvey: blocked)
    precondition(!s.busy && !s.canShare)
    s.runAdapter(action, route: .hs29, serial: false, requestID: request,
      runInspection: { _, _, _, _ in VehicleCapture(note: "No replies", log: "") },
      runSurvey: blocked)
    finish()
    waitFor("closed")
    precondition(s.captureRevision == old && !s.canShare)

    let archive = try String(contentsOfFile: "tests/fixtures/archive.log", encoding: .utf8)
    let ids = ["F111", "F191", "F112", "F113", "F188", "F124"]
    let frames = archive + ids.enumerated().map { i, id in
      "(1.0\(i)) hs0 18DAF110#0762\(id)54455331\n"
    }.joined()
    let scan: Session.SurveyRunner = { year, engine, serial, _ in
      precondition(year == 2008 && engine == "3.6 TDV8" && serial)
      return VehicleCapture(note: "20 received frames", log: frames)
    }
    let cancel = ask("inspection")
    precondition(review.currentScan(in: s, serial: true) == nil)
    s.runAdapter(action, route: .hs29, serial: true, requestID: cancel,
      runInspection: scan, runSurvey: blocked)
    precondition(s.runningRequest(cancel) && s.surveyAction == action && s.activeSurvey != nil)
    s.decline(cancel)
    precondition(s.stopping)
    finish()
    waitFor("closed")
    precondition(s.capture?.scanOutcome?.operatorStop == true && !s.canShare)
    let fresh = ask("inspection")
    s.runAdapter(action, route: .hs29, serial: true, requestID: fresh,
      runInspection: blocked, runSurvey: blocked)
    precondition(!s.busy && s.unsavedLog != nil)
    s.discardCapture()
    s.notice = ""
    s.runAdapter(action, route: .hs29, serial: true, requestID: fresh,
      runInspection: scan, runSurvey: blocked)
    finish()
    precondition(s.canShare && s.page == .reader && s.captureRevision != old)
    precondition(s.activeSurvey == nil && !s.adapterActive && !s.stopping)
    precondition(s.capture?.scanOutcome?.operation == "inspection")
    precondition(s.capture?.moduleParts.map(\.identifier) == ids)
    precondition(s.capture?.freezeFrames.count == 2 && s.capture?.faults.count == 1)
    precondition(s.capture?.snapshotCoverage.first?.verified == true)
    precondition(s.diagnosticReport.contains("Snapshot coverage") && s.diagnosticReport.contains("F111"))
    waitFor("waiting")
    _ = call("inspect_packets", ["offset": 0], reject: true)
    s.share(fresh, revision: old)
    waitFor("waiting")
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let result = call("diagnose_session")
    precondition((result["scan_outcome"] as? Object)?["operation"] as? String == "inspection")
    precondition((result["app_session"] as? Object)?["action"] as? String == "inspection")
    precondition(result["fault_count"] as? Int == 1 && result["freeze_frame_count"] as? Int == 2)
    precondition((result["module_parts"] as? [Object])?.count == 6)
    s.discardCapture()
    waitFor("closed")
    print("Detailed scan · Mac and MCP approval, cancellation, snapshots and parts passed")
    return
  }
  if vin29Only {
    let action = AdapterAction.vin29
    let manual = s.options.first { $0.year == 2005 }!
    s.choose(manual)
    s.transportSerial = true
    let warning = s.adapterReview(action, route: .ms11).warning
    precondition(action.usesCAN && action.usesSurveyControl && !action.selectable && action.replacesSession)
    for term in ["USB serial", "HS · 29-bit", "500 kbit/s", "pins 6 and 14", "18DB33F1",
      "18DAF1xx", "18DAxxF1", "09 00", "09 02", "full VIN", "No fault queries or writes"] {
      precondition(warning.contains(term))
    }
    precondition(!warning.contains(s.title) && !warning.contains("22 F1 90") && !warning.contains("7DF"))
    precondition(vin29Capture(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
    let stop = SurveyControl()
    stop.stop()
    precondition(vin29Capture(serial: true, confirmed: true, control: stop).log.isEmpty)
    let saved = try String(contentsOfFile: "tests/fixtures/vin29.log", encoding: .utf8)
    let reply = String(saved.drop { $0 != "\n" }.dropFirst())
    let note = "10 received frames"
    let read: @Sendable (Bool, SurveyControl) -> VehicleCapture = { serial, _ in
      precondition(serial)
      return VehicleCapture(note: note, log: reply)
    }
    let blocked: @Sendable (Bool, SurveyControl) -> VehicleCapture = { _, _ in
      fatalError("VIN read without a matching approval")
    }
    precondition(vin29Log(log: saved) && !vin29Log(log: survey) && !cal29Log(log: saved))
    precondition(vehicleMatch(log: saved) == nil)
    s.adopt(analyze(log: saved), rawMode: false, synthetic: true, sourceText: saved)
    precondition(s.profile == manual && s.vin.isEmpty && s.capture?.vinSearch?.profile?.year == 2008)
    let original = s.captureRevision
    _ = call("request_session", ["action": "vin29", "serial": true], reject: true)
    let stale = ask("vin29")
    precondition(!s.canShare && s.requestedCapture == nil && s.request?.usesSharedTransport == true)
    let approval = ConnectionApproval(id: stale, code: s.request!.code, revision: original,
      scan: action, profile: s.title, serial: true, detail: warning)
    precondition(approval.currentScan(in: s, serial: true) == .vin29)
    precondition(approval.currentScan(in: s, serial: false) == nil)
    s.runAdapter(action, route: .hs29, serial: false, requestID: stale, runVin29: blocked)
    precondition(!s.busy && !s.notice.isEmpty)
    s.notice = ""
    s.runAdapter(.identify, route: .hs29, serial: true, requestID: stale, runIdentification: blocked)
    precondition(!s.busy && !s.notice.isEmpty)
    s.decline(stale)
    waitFor("closed")
    s.notice = ""
    s.runAdapter(action, route: .hs29, serial: true, requestID: stale, runVin29: blocked)
    precondition(!s.busy && !s.notice.isEmpty)
    for other in ["identify", "cal29"] {
      let wrong = ask(other)
      s.notice = ""
      s.runAdapter(action, route: .hs29, serial: true, requestID: wrong, runVin29: blocked)
      precondition(!s.busy && !s.notice.isEmpty)
      s.decline(wrong)
      waitFor("closed")
    }
    s.notice = ""
    let empty = ask("vin29")
    s.runAdapter(action, route: .hs29, serial: true, requestID: empty,
      runVin29: { _, _ in VehicleCapture(note: "No adapter", log: "") })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.captureRevision == original && s.profile == manual && !s.notice.isEmpty)
    let replaced = ask("vin29")
    s.runAdapter(action, route: .hs29, serial: true, requestID: replaced, runVin29: read)
    s.adopt(analyze(log: survey), rawMode: false, synthetic: true, sourceText: survey)
    let replacement = s.captureRevision
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.captureRevision == replacement && s.profile == manual && s.vin.isEmpty)
    let partial = reply.split(separator: "\n").dropLast().joined(separator: "\n") + "\n"
    for failed in [VehicleCapture(note: "9 received frames", log: partial),
      VehicleCapture(note: note + " Cleanup uncertain", log: reply)] {
      s.notice = ""
      let id = ask("vin29")
      s.runAdapter(action, route: .hs29, serial: true, requestID: id, runVin29: { _, _ in failed })
      finish()
      waitFor("closed")
      precondition(!s.canShare && s.profile == manual && s.vin.isEmpty && !s.notice.isEmpty)
      precondition(s.unsavedLog != nil && s.capture?.vinSearch?.profile == nil)
      s.discardCapture()
    }
    s.notice = ""
    let cancelled = ask("vin29")
    s.runAdapter(action, route: .hs29, serial: true, requestID: cancelled, runVin29: read)
    precondition(s.activeSurvey != nil && s.surveyAction == action && s.runningRequest(cancelled))
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    precondition(s.stopping)
    finish()
    precondition(s.profile == manual && s.vin.isEmpty && !s.canShare && s.unsavedLog != nil)
    precondition(s.capture?.scanOutcome?.operatorStop == true && !vin29Log(log: s.unsavedLog!))
    s.discardCapture()
    s.notice = ""
    let fresh = ask("vin29")
    s.runAdapter(action, route: .hs29, serial: true, requestID: fresh, runVin29: read)
    finish()
    precondition(s.canShare && s.page == .reader && s.captureRevision != original)
    precondition(s.activeSurvey == nil && !s.adapterActive && s.notice.isEmpty)
    precondition(s.profile.year == 2008 && s.profile.engine == "3.6 TDV8" && s.vehicleMatches)
    precondition(s.vin == "SALLMAM738A123456" && s.capture?.faults.isEmpty == true)
    precondition(s.capture?.scanOutcome?.operation == "vin29" && s.unsavedLog == saved)
    precondition(s.capture?.vinSearch?.step == nil && s.capture?.vinSearch?.source == "hs0 18DAF110")
    precondition(s.diagnosticReport.contains("29-bit OBD VIN · Mode 09"))
    waitFor("waiting")
    _ = call("inspect_packets", ["offset": 0], reject: true)
    s.share(fresh, revision: original)
    waitFor("waiting")
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let result = call("diagnose_session")
    precondition((result["scan_outcome"] as? Object)?["operation"] as? String == "vin29")
    precondition((result["app_session"] as? Object)?["action"] as? String == "vin29")
    s.transportSerial = false
    waitFor("closed")
    s.discardCapture()
    precondition(s.vin.isEmpty && !s.vehicleMatches && s.sourceIndex.identity == nil)
    print("29-bit VIN · Mac transport approval, cancellation, profile selection and separate MCP sharing passed")
    return
  }
  if identifyOnly {
    let action = AdapterAction.identify
    precondition(action.usesCAN && action.usesSurveyControl && !action.selectable)
    precondition(action.replacesSession && action.rawValue == "identify")
    let warning = action.warning(.hs29, serial: true)
    for term in ["6/14", "3/11", "11-bit", "29-bit", "USB serial", "22 F1 90", "No fault queries"] {
      precondition(warning.contains(term))
    }
    precondition(!warning.contains("19 02") && vinSearchRoutes().count == 10)
    for r in vinSearchRoutes() { precondition(warning.contains(r.requestId)) }
    precondition(
      vehicleSearch(serial: false, confirmed: false, control: SurveyControl()).log.isEmpty)
    let stop = SurveyControl()
    stop.stop()
    precondition(vehicleSearch(serial: true, confirmed: true, control: stop).log.isEmpty)
    let reply = survey.split(separator: "\n").prefix(3).joined(separator: "\n") + "\n"
    let note = "Board 5 · status 1 · firmware 1.1.16.0 · 3 received frames\n"
      + String(repeating: "No response in window\n", count: 7)
    let saved = annotateScan(log: reply, note: note, operation: "identify", year: 2005)
    let manual = s.options.first { $0.year == 2005 }!
    s.choose(manual)
    s.adopt(analyze(log: saved), rawMode: false, synthetic: true, sourceText: saved)
    precondition(s.profile == manual && s.vin.isEmpty && vehicleMatch(log: saved)?.year == 2008)
    let original = s.captureRevision
    _ = call("request_session", ["action": "identify", "serial": true], reject: true)
    let stale = ask("identify")
    precondition(!s.canShare && s.requestedCapture == nil)
    s.share(stale, revision: original)
    precondition(!s.notice.isEmpty && s.request?.shared == false)
    s.notice = ""
    s.choose(s.options.first { $0.year == 2008 }!)
    s.runAdapter(.survey, route: .hs11, serial: false, requestID: stale,
      runSurvey: { _, _, _, _ in fatalError("VIN request must never authorize a survey") })
    precondition(!s.busy && !s.notice.isEmpty)
    s.choose(manual)
    s.notice = ""
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    s.runAdapter(action, route: .hs11, serial: false, requestID: stale,
      runIdentification: { _, _ in fatalError("Expired request") })
    precondition(!s.busy && !s.notice.isEmpty)
    s.notice = ""
    let empty = ask("identify")
    s.runAdapter(action, route: .hs11, serial: false, requestID: empty,
      runIdentification: { _, _ in VehicleCapture(note: "No adapter", log: "") })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.captureRevision == original && s.profile == manual)
    precondition(!s.notice.isEmpty && s.unsavedLog == nil)
    s.notice = ""
    s.runAdapter(action, route: .hs11, serial: false,
      runIdentification: { _, _ in
        VehicleCapture(note: note + " Cleanup incomplete", log: reply)
      })
    finish()
    precondition(!s.notice.isEmpty && s.profile == manual && s.sourceIndex.identity == nil)
    precondition(s.captureWarning != nil && s.vin.isEmpty)
    precondition(s.sourceIndex.warnings.filter { $0 == "VIN search unconfirmed" }.count == 1)
    let blocked = ask("identify")
    s.runAdapter(action, route: .hs11, serial: false, requestID: blocked,
      runIdentification: { _, _ in fatalError("Unsaved session must be protected") })
    precondition(!s.busy && !s.canShare)
    s.decline(blocked)
    waitFor("closed")
    s.discardCapture()
    s.notice = ""
    let cancelled = ask("identify")
    s.runAdapter(action, route: .hs11, serial: false, requestID: cancelled,
      runIdentification: { _, _ in
        VehicleCapture(note: note, log: reply)  // Stop raced with a completed read.
      })
    precondition(s.activeSurvey != nil && s.surveyAction == .identify && s.runningRequest(cancelled))
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    precondition(s.stopping)
    finish()
    precondition(s.profile == manual && s.vin.isEmpty && !s.canShare && s.unsavedLog != nil)
    precondition(s.capture?.scanOutcome?.operatorStop == true)
    precondition(vehicleMatch(log: s.unsavedLog!) == nil)
    s.discardCapture()
    s.notice = ""
    let interrupted = ask("identify")
    s.runAdapter(action, route: .hs11, serial: false, requestID: interrupted,
      runIdentification: { _, _ in VehicleCapture(note: note + " Cleanup uncertain", log: reply) })
    finish()
    waitFor("closed")
    precondition(!s.canShare && s.profile == manual && s.vin.isEmpty)
    s.discardCapture()
    s.notice = ""
    let fresh = ask("identify")
    s.runAdapter(action, route: .hs11, serial: true, requestID: fresh,
      runIdentification: { serial, _ in
        precondition(serial)
        return VehicleCapture(note: note, log: reply)
      })
    finish()
    precondition(s.canShare && s.page == .reader && s.captureRevision != original)
    precondition(s.activeSurvey == nil && !s.adapterActive && s.notice.isEmpty)
    precondition(s.profile.year == 2008 && s.profile.engine == "3.6 TDV8" && s.vehicleMatches)
    precondition(s.vin == "SALLMAM738A123456" && s.capture?.faults.isEmpty == true)
    precondition(s.capture?.scanOutcome?.operation == "identify" && s.unsavedLog == saved)
    precondition(s.capture?.vinSearch?.step == 8 && s.capture?.vinSearch?.source == "hs0 18DAF110")
    waitFor("waiting")
    _ = call("inspect_packets", ["offset": 0], reject: true)
    s.share(fresh, revision: original)
    waitFor("waiting")
    s.share(fresh, revision: s.captureRevision)
    waitFor("ready")
    let result = call("diagnose_session")
    precondition((result["scan_outcome"] as? Object)?["operation"] as? String == "identify")
    precondition((result["app_session"] as? Object)?["action"] as? String == "identify")
    precondition(result["fault_count"] as? Int == 0)
    s.decline(fresh)
    waitFor("closed")
    s.discardCapture()
    precondition(s.vin.isEmpty && !s.vehicleMatches && s.sourceIndex.identity == nil)
    print("VIN · Mac and MCP approval, automatic profile, cancellation and log isolation passed")
    return
  }
  if boardOnly {
    let prompt = Connection(client: .persist, helper: bundled, args: ["--app", "--usb"]).usbPrompt
    for term in ["check_connection", "usb_identification", "arm true", "watch_id", "state is armed", "reference_layout_only", "within 60 seconds", "vehicle end", "action board", "action adapter_check", "metadata.one_matching_serial_port", "stable_samples", "coverage.app_session.board"] {
      precondition(prompt.contains(term))
    }
    for client in Client.allCases where client != .persist {
      let prompt = Connection(client: client, helper: bundled, args: ["--app","--usb"]).usbPrompt
      precondition(prompt.contains("rr-diagnostics MCP") && prompt.contains("action board") && prompt.contains("action adapter_check"))
      precondition(!prompt.contains("mcp_call") && !prompt.contains("mcp_tools"))
    }
    s.adopt(analyze(log: fixture), rawMode: false, log: fixture, synthetic: true)
    let revision = s.captureRevision
    let originalUSB = s.usb
    _ = call("request_session", ["action": "board", "serial": true], reject: true)
    _ = call("request_session", ["action": "board"], reject: true)
    let armed = call("collect_usb", ["arm": true, "wait_seconds": 90])
    precondition(armed["state"] as? String == "armed" && armed["metadata"] == nil)
    _ = call("request_session", ["action": "board"], reject: true)
    let collected = call("collect_usb", ["watch_id": armed["watch_id"] as! String, "wait_seconds": 90])
    precondition(collected["synthetic"] as? Bool == true && collected["prepared"] as? Bool == true)
    let id = ask("board")
    precondition(call("check_connection")["status"] as? String == "busy")
    precondition(s.request?.id == id && s.request?.shared == false)
    precondition(s.boardRequestCurrent(id, serial: false))
    precondition(!s.canShare && s.requestedCapture == nil && s.sharedBoardSummary == nil)
    s.share(id, revision: revision)
    precondition(!s.notice.isEmpty && s.request?.shared == false)
    s.notice = ""
    waitFor("waiting")
    _ = call("inspect_packets", ["offset": 0], reject: true)
    _ = call("request_session", ["action": "current"], reject: true)
    s.transportSerial = true
    precondition(!s.boardRequestCurrent(id, serial: false))
    precondition(s.boardRequestCurrent(id, serial: true))
    try testBoardReview(s, id: id)
    precondition(s.updateHold != nil)
    s.busy = true
    precondition(!s.boardRequestCurrent(id, serial: true))
    s.busy = false
    s.adapterActive = true
    precondition(!s.boardRequestCurrent(id, serial: true))
    s.adapterActive = false
    _ = call("request_session", ["action": "release"])
    waitFor("idle")
    precondition(!s.boardRequestCurrent(id, serial: true))
    _ = call("request_session", ["action": "board"], reject: true)
    precondition(call("collect_usb", ["wait_seconds": 90])["synthetic"] as? Bool == true)
    s.transportSerial = false
    let setup = ask("adapter_check")
    precondition(s.page == .assistant && s.request?.adapterCheck == true)
    precondition(!s.canShare && s.requestedCapture == nil && s.boardRequestCurrent(setup, serial: true))
    precondition(!s.boardRequestCurrent(setup, serial: false))
    s.decline(setup)
    waitFor("closed")
    _ = call("request_session", ["action": "adapter_check"], reject: true)
    _ = call("collect_usb", ["wait_seconds": 90])
    s.transportSerial = true
    let next = ask("board")
    precondition(next != id && !s.boardRequestCurrent(id, serial: true))
    s.decline(next)
    waitFor("closed")
    let current = ask("current")
    precondition(!s.boardRequestCurrent(current, serial: true) && s.canShare)
    s.decline(current)
    waitFor("closed")
    precondition(s.captureRevision == revision && s.unsavedLog == fixture && s.usb == originalUSB)
    print("MCP · board request, transport, busy, cancellation and open log isolation passed")

    let listenPrompt = Connection(client: .persist, helper: bundled, args: ["--app", "--usb"]).listenPrompt
    for term in ["mcp_tools", "mcp_call", "check_connection", "collect_usb", "wait_seconds 3",
      "stable_samples", "device_release 0110", "metadata.one_matching_serial_port",
      "action listen_29", "coverage.app_session.reception", "action release"] {
      precondition(listenPrompt.contains(term))
    }
    s.page = .reader
    _ = call("collect_usb", ["wait_seconds": 90])
    let listen = ask("listen_29")
    let code = s.request!.code
    precondition(s.page == .assistant && !s.canShare && s.requestedCapture == nil)
    precondition(!s.boardRequestCurrent(listen, serial: true) && !s.boardRequestCurrent(listen, serial: false))
    try testBoardReview(s, id: listen)
    s.recordCAN(listen, code: code)
    precondition(!s.busy && s.listeningFor == nil && s.unsavedLog == fixture)
    s.discardCapture()
    try testBoardReview(s, id: listen)
    s.recordCAN(listen, code: code + "X")
    s.recordCAN(id, code: code)
    precondition(!s.busy && !s.adapterActive && s.listeningFor == nil)
    s.busy = true
    s.recordCAN(listen, code: code)
    precondition(!s.adapterActive && s.listeningFor == nil)
    s.busy = false
    s.importing = true
    s.recordCAN(listen, code: code)
    precondition(!s.busy && !s.adapterActive && s.listeningFor == nil)
    s.importing = false
    s.decline(listen)
    waitFor("closed")
    s.recordCAN(listen, code: code)
    precondition(!s.busy && !s.adapterActive && s.listeningFor == nil)
    // The test peer supplies revision 0100. Reject it before USB access.
    _ = call("collect_usb", ["wait_seconds": 90])
    let freshListen = ask("listen_29")
    s.recordCAN(freshListen, code: s.request!.code)
    precondition(s.busy && s.adapterActive && s.listeningFor == freshListen)
    finish()
    waitFor("closed")
    precondition(!s.adapterActive && s.listeningFor == nil && s.notice.contains("0110"))
    precondition(s.unsavedLog == nil && s.capture == nil && !s.canShare)
    print("CAN listening · guarded consent, open logs, decline and revision mismatch passed")
    s.transportSerial = false
    s.choose(s.options.first { $0.year == 2010 }!)
    precondition(!AdapterAction.hsIds.supports(s.profile))
    s.runAdapter(.hsIds, route: .hs29, serial: true, runStrategy: { _, _, _ in fatalError() })
    s.runAdapter(.protocolCheck, route: .hs11, serial: false, runProtocol: { _ in fatalError() })
    s.runAdapter(.protocolCheck, route: .hs11, serial: true, requestID: freshListen,
      runProtocol: { _ in fatalError() })
    precondition(!s.busy && !s.adapterActive)
    s.choose(s.options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!)
    let probeLog = "# rr-obd-probe-v1\n# result Incomplete protocol check\n"
    for action in [AdapterAction.protocolCheck, .hsIds] {
      let review = s.adapterReview(action, route: .hs11)
      precondition(review.serial && review.warning.contains("USB serial") && action.supports(s.profile))
      s.runAdapter(action, route: .hs11, serial: true,
        runProtocol: { _ in VehicleCapture(note: "Discovery test · Incomplete protocol check", log: probeLog) },
        runStrategy: { year, engine, _ in
          precondition(year == 2008 && engine == "3.6 TDV8")
          return VehicleCapture(note: "IDs test", log: "(1.000000) hs0 18DAF110#037F223100000000\n")
        })
      precondition(s.busy && s.adapterActive && s.surveyAction == action)
      finish()
      precondition(s.raw == (action == .protocolCheck) && s.unsavedLog != nil)
      precondition(s.usb.contains(action == .protocolCheck ? "Discovery test" : "IDs test"))
      if action == .protocolCheck { precondition(s.captureWarning != nil) }
      s.discardCapture()
    }
    let watch = s.adapterReview(.hsWatch, route: .hs11)
    precondition(watch.serial && watch.warning.contains("No diagnostic requests"))
    let ids = ["0100010253414C4C", "024D414D32343841", "0330303030303014", "0415161718191A1B"]
    let activityLog = "# rr-hs-watch-v1\n# window 1/12\n" +
      (0..<8).map { "(\($0).000000) hs0 17D1FFF0#\(ids[$0 % 4])\n" }.joined()
    s.runAdapter(.hsWatch, route: .hs11, serial: true, runWatch: { _ in
      VehicleCapture(note: "HS watch", log: activityLog)
    })
    finish()
    precondition(s.raw && s.unsavedLog == activityLog && s.capture?.packets.count == 8)
    precondition(s.usb.contains("2008 · 3.6 TDV8 candidate") && !s.usb.contains("SALLM"))
    precondition(s.capture?.vins.isEmpty == true && s.capture?.responders.isEmpty == true)
    s.discardCapture()
    let probeURL = root.appendingPathComponent("probe.log")
    try probeLog.write(to: probeURL, atomically: true, encoding: .utf8)
    s.read(probeURL)
    finish()
    precondition(s.raw && s.capture?.truncated == true && s.capture?.faults.isEmpty == true)
    print("OBD discovery and software checks · local serial only, consent, profile and capture modes passed")
    return
  }
  if !measurementsOnly {
    _ = call("request_session", ["action": "board"], reject: true)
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
    let empty = ask("survey")
    precondition(!s.canShare)
    s.runAdapter(
      .survey, route: .hs29, serial: true, requestID: empty,
      runSurvey: { _, _, _, _ in
        VehicleCapture(note: "Test failure", log: "")
      })
    finish()
    precondition(s.raw && !s.canShare)
    waitFor("closed")
    let fresh = ask("survey")
    s.runAdapter(
      .survey, route: .hs29, serial: false, requestID: fresh,
      runSurvey: { year, engine, serial, _ in
        precondition(year == 2008 && engine == "3.6 TDV8" && !serial)
        return VehicleCapture(
          note: "Incomplete session · Stopped by operator · 12 received frames", log: survey)
      })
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

    s.discardCapture()
    s.allowRequests(true, home: root)
  }
  let profile: Object = ["year": 2008, "engine": "3.6 TDV8"]
  guard let db = s.sdd, db.hasMeasurements() else {
    _ = call("request_measurement", ["year": 2008, "engine": "3.6 TDV8", "key": 0], reject: true)
    s.refreshRequest()
    precondition(s.request == nil && !s.busy && !s.adapterActive)
    return
  }
  let choices = call("list_monitor_options", profile)["choices"] as! [Object]
  func key(_ identifier: String) -> UInt32 {
    let row = choices.first {
      $0["module"] as? String == "PCM" && $0["identifier"] as? String == identifier
    }!
    return (row["key"] as! NSNumber).uint32Value
  }
  let wanted = key("0504")
  let other = key("0505")
  precondition(wanted != other)
  func askMeasurement(_ key: UInt32, extras: [UInt32] = []) -> UInt64 {
    var params: Object = ["year": 2008, "engine": "3.6 TDV8", "key": key]
    if !extras.isEmpty { params["additional_keys"] = extras }
    let reply = call("request_measurement", params)
    waitFor("waiting")
    let request = s.request!
    let measurement = request.measurement!
    precondition(request.code == reply["code"] as? String && !request.shared && !request.survey)
    precondition(
      measurement.key == key && measurement.year == 2008 && measurement.engine == "3.6 TDV8")
    precondition(measurement.additionalKeys == extras)
    precondition(!s.canShare && !s.busy && !s.adapterActive)
    return request.id
  }
  func rejectApproval(_ id: UInt64, _ review: MeasurementReview) {
    s.runAdapter(
      .monitor, route: .hs11, serial: review.serial, requestID: id, measurement: review,
      runMeasurement: { _, _ in fatalError("Mismatched or stale review ran") })
    precondition(!s.busy && s.activeMonitor == nil && !s.canShare)
  }
  _ = call(
    "request_measurement", ["year": 2008, "engine": "3.6 TDV8", "key": UInt32.max], reject: true)
  _ = call(
    "request_measurement", ["year": 2006, "engine": "4.2 V8 SC", "key": wanted], reject: true)
  _ = call(
    "request_measurement", ["year": 2008, "engine": "3.6 TDV8", "key": wanted, "confirmed": true],
    reject: true)
  let another = choices.first { $0["module"] as? String != "PCM" }!
  let foreign = (another["key"] as! NSNumber).uint32Value
  for invalid: [UInt32] in [[wanted], [other, other], [foreign], [UInt32.max], Array(repeating: other, count: 6)] {
    _ = call("request_measurement", ["year": 2008, "engine": "3.6 TDV8", "key": wanted,
      "additional_keys": invalid], reject: true)
    s.refreshRequest()
    precondition(s.request == nil && !s.adapterActive)
  }
  // Starting a measurement must not offer the previously open scan to the helper.
  s.adopt(analyze(log: survey), rawMode: false, synthetic: true, sourceText: survey)
  let previous = s.captureRevision
  let wrong = askMeasurement(other)
  let wrongReview = s.measurementReview(requestID: wrong)!
  precondition(wrongReview.option.key == other)
  s.share(wrong, revision: previous)
  waitFor("waiting")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  s.decline(wrong)
  waitFor("closed")
  let abandoned = askMeasurement(wanted)
  rejectApproval(abandoned, wrongReview)
  let correctProfile = s.profile
  s.choose(s.options.first { $0.year == 2006 }!)
  precondition(s.measurementReview(requestID: abandoned) == nil)
  s.choose(correctProfile)
  s.sdd = nil
  precondition(s.measurementReview(requestID: abandoned) == nil)
  s.sdd = db
  let staleReview = s.measurementReview(requestID: abandoned)!
  _ = call("request_session", ["action": "release"])
  waitFor("idle")
  rejectApproval(abandoned, staleReview)
  let id = askMeasurement(wanted)
  precondition(id != abandoned && s.measurementReview(requestID: abandoned) == nil)
  let review = s.measurementReview(requestID: id)!
  precondition(review.option.key == wanted && review.option.identifier == "0504")
  let log = try String(contentsOfFile: "tests/fixtures/measurement.log", encoding: .utf8)
  s.runAdapter(
    .monitor, route: .hs11, serial: review.serial, requestID: id, measurement: review,
    runMeasurement: { approved, _ in
      precondition(
        approved.option.key == wanted && approved.year == 2008 && approved.engine == "3.6 TDV8")
      return VehicleCapture(note: "Synthetic measurement", log: log)
    })
  precondition(s.runningRequest(id) && !s.runningRequest(abandoned))
  finish()
  precondition(!s.runningRequest(id))
  precondition(s.canShare && s.unsavedLog == log && s.captureRevision != previous)
  s.share(id, revision: previous)
  waitFor("waiting")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  s.share(id, revision: s.captureRevision)
  waitFor("ready")
  let measured = call("diagnose_session")
  let samples = (measured["monitor"] as! Object)["samples"] as! [Object]
  precondition(
    samples.count == 7 && samples.first?["value"] as? Double == 36
      && samples.last?["value"] as? Double == 72)
  precondition(
    samples.allSatisfy {
      $0["source"] as? String == "hs0 18DAF110"
        && ($0["signal"] as? String)?.contains("0504") == true
    })
  precondition(s.measurementReview(requestID: id) == nil)
  _ = call("request_session", ["action": "release"])
  waitFor("idle")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  precondition(!s.canShare && s.unsavedLog == log)
  print(
    "SDD relay · synthetic recording, separate sharing, seven converted samples and release passed")

  s.discardCapture()
  let group = askMeasurement(wanted, extras: [other])
  let consent = s.measurementReview(requestID: group)!
  precondition(consent.keys == [wanted, other] && consent.code == s.request?.code)
  precondition(consent.warning.contains("22 05 04") && consent.warning.contains("22 05 05"))
  rejectApproval(group, review)
  let pair = try String(contentsOfFile: "tests/fixtures/interleaved.log", encoding: .utf8)
  let decoded = db.reopenMeasurement(log: pair)
  precondition(decoded.samples.count == 30)
  s.runAdapter(
    .monitor, route: .hs11, serial: consent.serial, requestID: group, measurement: consent,
    runMeasurement: { approved, _ in
      precondition(approved.keys == [wanted, other])
      return VehicleCapture(note: "Synthetic interleaved replies", log: pair)
    })
  finish()
  precondition(s.canShare && s.unsavedLog == pair)
  waitFor("waiting")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  s.share(group, revision: s.captureRevision)
  waitFor("ready")
  let shared = call("diagnose_session")
  let readings = (shared["monitor"] as! Object)["samples"] as! [Object]
  precondition(readings.count == 30)
  for (i, row) in readings.enumerated() {
    let signal = row["signal"] as! String
    precondition(signal.contains(i % 2 == 0 ? "0504" : "0505"))
    precondition(abs((row["value"] as! Double) - Double(100 + 10 * i) * 0.36) < 1e-8)
    precondition(abs((row["time"] as! Double) - (0.35 + Double(i) * 0.3)) < 1e-8)
  }
  _ = call("request_session", ["action": "release"])
  waitFor("idle")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  print("SDD relay · two banks, distinct timestamps, ordered consent and separate sharing passed")

  s.discardCapture()
  let unscaled = choices.first {
    $0["module"] as? String == "TCCM" && $0["identifier"] as? String == "D906"
  }!
  precondition((unscaled["title"] as! String).hasPrefix("raw count"))
  let rawKey = (unscaled["key"] as! NSNumber).uint32Value
  // This is a valid PCM log, but the operator selected a transfer-case measurement.
  let mismatch = askMeasurement(rawKey)
  let incorrect = s.measurementReview(requestID: mismatch)!
  s.runAdapter(
    .monitor, route: .hs11, serial: incorrect.serial, requestID: mismatch, measurement: incorrect,
    runMeasurement: { _, _ in VehicleCapture(note: "Synthetic mismatched recording", log: log) })
  finish()
  precondition(!s.canShare && s.unsavedLog == log && s.notice.contains("stays on this Mac"))
  waitFor("closed")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  s.discardCapture()
  let rawID = askMeasurement(rawKey)
  let rawReview = s.measurementReview(requestID: rawID)!
  precondition(rawReview.warning.contains("raw count") && rawReview.warning.contains("22 D9 06"))
  let rawLog = try String(contentsOfFile: "tests/fixtures/unscaled.log", encoding: .utf8)
  s.runAdapter(
    .monitor, route: .hs11, serial: rawReview.serial, requestID: rawID, measurement: rawReview,
    runMeasurement: { approved, _ in
      precondition(approved.keys == [rawKey])
      return VehicleCapture(note: "Synthetic TCCM replies", log: rawLog)
    })
  // The fake callback supplies a log but has no hardware tick stream.
  s.pendingReadings = db.reopenMeasurement(log: rawLog).samples
  finish()
  precondition(s.canShare && s.unsavedLog == rawLog && s.diagnosticReport.contains("raw count"))
  waitFor("waiting")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  s.share(rawID, revision: s.captureRevision)
  waitFor("ready")
  let monitor = call("diagnose_session")["monitor"] as! Object
  let counts = monitor["samples"] as! [Object]
  precondition(counts.map { ($0["value"] as! NSNumber).doubleValue } == [32767, 32768, 65535])
  precondition(counts.allSatisfy { ($0["signal"] as! String).contains("raw count") })
  _ = call("request_session", ["action": "release"])
  waitFor("idle")
  _ = call("inspect_packets", ["offset": 0], reject: true)
  print("SDD relay · synthetic raw TCCM counts, report, sharing and release passed")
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

@MainActor func testEventReview() {
  let labels = ["", "ONE", "TWO", "SIX", "ONE"]
  let times = ["", "19:32", "21:44", "23:55", "19:32"]
  var log = ""
  for tick in 0...300 {
    let second = Double(tick) / 50
    log += "(\(second)) hs0 111#00\n"
    if (100...250).contains(tick) && tick % 50 == 0 {
      let i = tick / 50 - 1
      let label = labels[i].utf8.map { String(format: "%02X", $0) }.joined()
      let clock = times[i].split(separator: ":").map { String(format: "%02X", Int($0)!) }.joined()
      log += "(\(second)) hs0 123#AA\(label)\n(\(second)) hs0 456#AA\(clock)\n"
    }
  }
  let analysis = inspectLog(log: log, raw: true)
  let s = Session(loadLibrary: false)
  s.adopt(analysis, rawMode: true, synthetic: true, sourceText: log)
  let revision = s.captureRevision
  var form = EventReviewForm()
  precondition(!form.complete && form.rows.count == 5 && form.clock)
  for values in [times, labels] {
    form.rows = values.enumerated().map {
      EventReviewRow(seconds: String($0.offset + 1), value: $0.element)
    }
    precondition(form.complete && form.result == nil)
    form.result = form.compare(analysis)
    let r = form.result!
    precondition(r.issue == nil && r.total == 1 && r.candidates.count == 1)
    let hit = r.candidates[0]
    precondition(hit.source == (form.clock ? "hs0 456" : "hs0 123"))
    precondition(hit.byteIndex == 1 && hit.witness == "hs0 111")
    precondition(hit.windows.count == 5 && hit.windows[0].firstSeconds == nil)
    precondition(hit.windows[1].firstSeconds == 2 && hit.windows[1].matches == 1)
    form.clock.toggle()
    precondition(form.result == nil)
  }
  form.clock = false
  form.result = form.compare(analysis)
  form.rows[1].control = true
  precondition(form.result == nil && form.compare(analysis).issue != nil)
  form.rows[1].control = false
  form.result = form.compare(analysis)
  form.radius = "49"
  precondition(form.result == nil && form.compare(analysis).issue != nil)
  form.radius = "100"
  form.rows[2].value = ""
  precondition(!form.complete && form.compare(analysis).issue != nil)
  precondition(s.raw && revision == s.captureRevision && !s.canShare && !s.adapterActive)
  print("Clock and display · native event comparison and stale results checked")
}

@MainActor func testAutomatic() throws {
  let name = "rr-auto-" + UUID().uuidString
  let defaults = UserDefaults(suiteName: name)!
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(name, isDirectory: true)
  defer {
    defaults.removePersistentDomain(forName: name)
    try? FileManager.default.removeItem(at: root)
  }
  let s = Session(loadLibrary: false, requestDefaults: defaults)
  s.setupPersonalMode(folder: root)
  precondition(s.car.enabled && s.personalProfile && s.transportSerial && !s.listening)
  let replies = try String(contentsOfFile: "tests/fixtures/address.log", encoding: .utf8)
  let raw = "# rr-hs-watch-v1\n(1.0) hs0 17D1FFF0#0100010253414C4C\n"
  func settle() {
    let end = Date().addingTimeInterval(4)
    while (s.powerPending || s.busy) && Date() < end {
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    precondition(!s.powerPending && !s.busy && !s.adapterActive)
  }
  func poll(_ power: UInt32?, _ canRead: Bool = false, presence: Bool = false, retry: Bool = false) {
    s.pollCar(now: max(Date(), s.nextPowerCheck).addingTimeInterval(5), foreground: { true }, probe: { only in
      precondition(presence == only)
      return AutoPower(connected: power != nil, ready: power == 12400, millivolts: power ?? 0, issue: "")
    }, read: { _, _ in
      precondition(canRead)
      return AutoReading(raw: raw, log: retry ? "" : replies, note: retry ? "No repeated VIN" : "Test complete", retry: retry)
    })
    settle()
  }
  s.pollCar(foreground: { false }, probe: { _ in fatalError() })
  precondition(!s.powerPending)
  poll(nil)
  poll(0)
  precondition(s.car.phase == .power)
  poll(12400)
  poll(6000)
  poll(12400)
  precondition(s.car.phase == .checking)
  poll(12400, true)
  precondition(s.car.phase == .finished && s.car.latched && s.unsavedLog == nil && s.savedAutomatically)
  precondition(s.capture?.addressResults.count == 20 && s.updateHold == nil && s.request == nil)
  let file = s.captureURL!
  let folder = file.deletingLastPathComponent()
  let stored = try Session.captureText(file)
  let passive = try Session.captureText(folder.appendingPathComponent("CAN.log"))
  let journal = try Session.captureText(folder.appendingPathComponent("Journal.txt"))
  precondition(stored == replies && passive == raw && journal.contains("Test complete"))
  for url in [folder,file] {
    let mode = try FileManager.default.attributesOfItem(atPath: url.path)[.posixPermissions] as! NSNumber
    precondition(mode.intValue == (url == folder ? 0o700 : 0o600))
  }
  poll(12400, presence: true)
  poll(nil, presence: true)
  poll(12400)
  poll(12400, true, retry: true)
  precondition(s.car.phase == .waiting && s.raw && s.savedAutomatically)
  poll(12400)
  poll(12400, true)
  precondition(s.car.phase == .finished && s.captureURL != file && FileManager.default.fileExists(atPath: file.path))
  s.toggleAutomatic(false)
  let next = Session(loadLibrary: false, requestDefaults: defaults)
  next.setupPersonalMode(folder: root)
  precondition(!next.car.enabled)
  s.toggleAutomatic(true)
  s.read(file)
  settle()
  precondition(!s.mayConnect)
  s.backToLive()
  precondition(s.mayConnect && s.capture == nil && FileManager.default.fileExists(atPath: file.path))
  poll(12400)
  s.pollCar(now: s.nextPowerCheck.addingTimeInterval(2), foreground: { true },
    probe: { _ in AutoPower(connected:true, ready:true, millivolts:12400, issue:"") },
    read: { _, _ in
      Thread.sleep(forTimeInterval: 0.1)
      return AutoReading(raw: raw, log: "", note: "Cancelled", retry: true)
    })
  let end = Date().addingTimeInterval(2)
  while s.powerPending && end > Date() { RunLoop.main.run(until: Date().addingTimeInterval(0.005)) }
  precondition(s.adapterActive)
  s.stopSurvey()
  settle()
  precondition(s.car.latched && s.car.phase == .problem && s.savedAutomatically)
  s.discardCapture()
  s.recordingDirectory = file
  s.adopt(analyze(log: replies), rawMode: false, log: replies)
  precondition(s.captureURL == nil && s.unsavedLog == replies && !s.notice.isEmpty && !s.mayConnect)
  CarQuit.session = s
  precondition(CarQuit().applicationShouldTerminate(NSApp) == .terminateCancel)
  precondition(!s.closing && s.page == .reader)
  s.discardCapture()
  precondition(CarQuit().applicationShouldTerminate(NSApp) == .terminateNow)
  CarQuit.session = nil
  print("Automatic · USB, supply, background, scan, reconnect, stop, private files, quit and disk failure passed")
}

@MainActor func testDashboard() throws {
  let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: root) }
  let s = Session(loadLibrary: false)
  s.setupPersonalMode(folder: root)
  let approval = s.adapterReview(.dashboard, route: .ms29)
  precondition(approval.serial && approval.warning.contains("No diagnostic requests"))
  for (route, serial) in [(CanRoute.hs29, true), (.ms29, false)] {
    s.runAdapter(.dashboard, route: route, serial: serial, runDashboard: { _ in fatalError() })
    precondition(!s.busy && !s.notice.isEmpty)
    s.notice = ""
  }
  var lines = ["# rr-dashboard-v1"]
  var marked = 0
  for i in 1...90 {
    lines.append("# window \(i)/90 · 29-bit")
    for j in (i - 1) * 490 ..< i * 490 {
      if [3675, 10413, 30135].contains(j) {
        marked += 1
        lines.append("# display-mark \(marked)")
      }
      let id = String(1234567 + j % 19)
      let signal = j % 19 == 0 ? marked % 2 : j % 2
      lines.append("(\(Double(j) / 245.0)) ms0 0\(id)#FA0\(signal)000000000000")
    }
    let diff = i == 1 ? "First window for this format" : "added 0 [] · absent 0 []"
    lines.append("# observed \(i)/90 · 29-bit · 490 frames · 19 IDs · 0 excluded · " + diff)
  }
  lines.append("# result Dashboard recording complete · 90 windows · MS-CAN")
  let log = lines.joined(separator: "\n") + "\n"
  func settle() {
    let end = Date().addingTimeInterval(12)
    while s.busy && Date() < end { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
    precondition(!s.busy && !s.adapterActive)
  }
  func start() {
    s.runAdapter(.dashboard, route: .ms29, serial: true, describeAdapter: { "Test peer" },
      runDashboard: { _ in VehicleCapture(note: "Test", log: log) })
    precondition(s.recordingDashboard && s.page == .reader && !s.canMarkDisplay)
  }
  start()
  s.surveyStep = 12
  precondition(s.canMarkDisplay)
  s.lastMarkStep = 9
  precondition(!s.canMarkDisplay)
  s.surveyStep = 13
  precondition(s.canMarkDisplay)
  s.surveyStep = 88
  precondition(!s.canMarkDisplay)
  settle()
  precondition(s.savedAutomatically && s.raw && s.hasDashboardLog && s.unsavedLog == nil)
  precondition(s.capture?.dashboardEvidence?.markers == 3 && s.capture?.faults.isEmpty == true)
  precondition(s.diagnosticReport.contains("byte 1 bit 0"))
  precondition(s.diagnosticReport.contains("Minute search · 19 IDs checked · 0 fields"))
  let saved = s.captureURL!
  s.discardCapture()
  s.read(saved)
  settle()
  precondition(s.raw && s.capture?.dashboardEvidence?.markers == 3)
  start()
  s.stopSurvey()
  settle()
  precondition(s.savedAutomatically && s.capture?.truncated == true && s.capture?.dashboardEvidence == nil)
  precondition(s.capture?.packets.count == 44100)
  print("Dashboard · local recording, timing, autosave, reload and cancellation verified")
}
