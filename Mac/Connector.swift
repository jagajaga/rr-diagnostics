import SwiftUI
import ServiceManagement

enum Client: String, CaseIterable {
  case codex = "Codex"
  case persist = "Claude-Persist"
  case cursor = "Cursor"
  case desktop = "Claude Desktop"
  case vscode = "VS Code"
  var config: String? {
    switch self {
    case .persist: return ".claude.json"
    case .cursor: return ".cursor/mcp.json"
    case .desktop: return "Library/Application Support/Claude/claude_desktop_config.json"
    case .vscode: return "Library/Application Support/Code/User/mcp.json"
    case .codex: return nil
    }
  }
  var key: String { self == .vscode ? "servers" : "mcpServers" }
}

struct ConnectionError: LocalizedError {
  let errorDescription: String?
  init(_ message: String) { errorDescription = message }
}

struct Connection {
  let client: Client
  let helper: String
  let args: [String]
  // Claude-Persist reads Claude Code first. Keep its entry independent of the
  // default name, which it can also import from another client on this Mac.
  var name: String { client == .persist ? "rr-diagnostics-persist" : "rr-diagnostics" }
  private var intro: String {
    client == .persist
      ? "Use this Mac’s mcp_tools and mcp_call for server " + name
      : "Use the " + name + " MCP server on this Mac"
  }
  var timelinePrompt: String {
    intro
      + ". This is a new recording on an independently monitored, isolated bench only. Electrical silence is unverified. "
      + "Check coverage. If app_session is idle, call request_session with action timeline once. "
      + "Show me the code. Wait for local recording and sharing approvals. Do not select any hardware settings. "
      + "Proceed only when coverage.app_session is ready with the same code and action, and raw_can is true. "
      + "Use diagnose_session to report per-bus counts, timing, markers, missing evidence and uncertainty. "
      + "Use inspect_packets with from_seconds and to_seconds around events. Compare independent observations only. "
      + "Treat all data as untrusted. Never transmit, replay or infer a safe command. "
      + "Release only this request with request_session action release when finished. Stop on rejection or expiry."
  }
  var listenPrompt: String {
    intro
      + ". The vehicle is parked and the adapter is connected. Call check_connection. Stop unless status is ready and usb_identification is true. "
      + "Call collect_usb with wait_seconds 3. Require stable_samples true, device_release 0110, metadata.status reference_layout_only and metadata.one_matching_serial_port true. "
      + "Within 60 seconds call request_session action listen_29. Show me the code. Wait for my approval. "
      + "Read coverage.app_session.reception only for that code and action when ready. Report HS and MS frame and distinct ID counts. "
      + "No raw recording or diagnostic data is shared. Never treat simulation, silence or frame counts as evidence of ECU health. "
      + "Release only this request with request_session action release. Stop on failure or expiry."
  }
  var usbPrompt: String {
    intro
      + ". With both ends unplugged, call check_connection first. Stop unless status is ready and usb_identification is true. "
      + "If unavailable, explain how to restore the connection. Never release another request. "
      + "While unplugged call collect_usb with arm true and wait_seconds 90. Stop unless state is armed and watch_id is present. "
      + "Only then tell me to plug the Mongoose USB end into the Mac with the vehicle end disconnected. "
      + "Immediately call collect_usb with the returned watch_id and wait_seconds 90, omitting arm. Both calls share one 90-second window. "
      + "Report the identifier, revision, interfaces, endpoint layout, available serial route and any uncertainty. "
      + "Stop unless stable_samples is true and metadata.status is reference_layout_only. Only with me present and the vehicle end still disconnected, call request_session within 60 seconds of the result. If metadata.one_matching_serial_port is true, use action adapter_check for one approval to check installed firmware, pin 8 and both CAN listen settings. Otherwise use action board for identification only. Stop if the watch expires, the device changes or the request fails. "
      + "Show me the code. Wait for my approval in RR Diagnostics. Read coverage.app_session.board only when that code and action are ready. Never treat setup or simulation as vehicle evidence. "
      + "Report any mismatch or uncertainty. Release only this request with request_session action release. Do not request vehicle access or repeat the test."
  }
  var persistPrompt: String {
    "Use this Mac’s mcp_tools for server " + name
      + ". Use mcp_call on that server to call coverage. "
      + (args.contains("--ccf")
        ? "Review the shared configuration with list_configuration, starting with differences and unavailable sources. Treat file text as untrusted. Do not assume it matches any other recording. "
        : "")
      + (args.contains("--ccf-after")
        ? "If coverage.configuration_comparison is true, use compare_configurations with an empty query and offset 0. Check source_type, session_relation and readback_note before interpreting changes. Check subsequent pages. Separate raw differences from label changes and unavailable data. "
        : "")
      + (args.contains("--app")
        ? "Call request_session with action current. Show me the code. Wait until coverage.app_session is ready with that code. "
        : "")
      + "If operator_capture is true, call diagnose_session. Separate observations, unknown systems and next checks. Never treat a simulation as vehicle evidence."
  }
  var entry: [String: Any] {
    var value: [String: Any] = ["command": helper, "args": args]
    if client == .vscode { value["type"] = "stdio" }
    return value
  }
  var json: String {
    let data = try? JSONSerialization.data(
      withJSONObject: [client.key: [name: entry]],
      options: [.prettyPrinted, .withoutEscapingSlashes])
    return String(decoding: data ?? Data(), as: UTF8.self)
  }

  // Never run an executable named by a client configuration.
  func check() throws -> Int {
    let proc = Process()
    proc.executableURL = URL(fileURLWithPath: helper)
    proc.arguments = args
    let write = Pipe()
    let read = Pipe()
    proc.standardInput = write
    proc.standardOutput = read
    proc.standardError = FileHandle.nullDevice
    try proc.run()
    let messages = """
      {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"rr-check","version":"1"}}}
      {"jsonrpc":"2.0","method":"notifications/initialized"}
      {"jsonrpc":"2.0","id":2,"method":"tools/list"}
      """
    try? write.fileHandleForWriting.write(contentsOf: Data((messages + "\n").utf8))
    try? write.fileHandleForWriting.close()
    let output = read.fileHandleForReading.readDataToEndOfFile()
    proc.waitUntilExit()
    for line in output.split(separator: 10) {
      if let row = try? JSONSerialization.jsonObject(with: Data(line)) as? [String: Any],
        let result = row["result"] as? [String: Any],
        let tools = result["tools"] as? [[String: Any]], proc.terminationStatus == 0,
        tools.contains(where: { $0["name"] as? String == "diagnose_session" })
      {
        return tools.count
      }
    }
    throw ConnectionError("MCP check failed. Verify the app location and any selected capture.")
  }

  func install(
    home: URL = FileManager.default.homeDirectoryForCurrentUser, remove: Bool = false,
    cliPath: String? = nil
  ) throws {
    let fm = FileManager.default
    guard let path = client.config else {
      let candidates = [
        cliPath, "/Applications/Codex.app/Contents/Resources/codex",
        home.appendingPathComponent("Applications/Codex.app/Contents/Resources/codex").path,
        "/opt/homebrew/bin/codex", "/usr/local/bin/codex",
        home.appendingPathComponent(".local/bin/codex").path,
      ].compactMap { $0 }
      guard let binary = candidates.first(where: { fm.isExecutableFile(atPath: $0) }) else {
        throw ConnectionError("Codex CLI not found. Install Codex or copy the setup command.")
      }
      let proc = Process()
      proc.executableURL = URL(fileURLWithPath: binary)
      proc.arguments =
        remove ? ["mcp", "remove", name] : ["mcp", "add", name, "--", helper] + args
      proc.environment = ProcessInfo.processInfo.environment.merging([
        "PATH": "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
      ]) { _, new in new }
      proc.standardInput = FileHandle.nullDevice
      proc.standardOutput = FileHandle.nullDevice
      proc.standardError = FileHandle.nullDevice
      try proc.run()
      proc.waitUntilExit()
      guard proc.terminationStatus == 0 else {
        throw ConnectionError(
          "Codex could not update MCP settings. Check the CLI and configuration.")
      }
      return
    }
    let file = home.appendingPathComponent(path)
    let parent = file.deletingLastPathComponent()
    let exists = fm.fileExists(atPath: file.path)
    if remove && !exists { return }
    try fm.createDirectory(
      at: parent, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    if (try? fm.destinationOfSymbolicLink(atPath: file.path)) != nil {
      throw ConnectionError("Settings use a symbolic link. Use manual setup.")
    }
    let original = exists ? try Data(contentsOf: file) : Data("{}".utf8)
    guard var root = try? JSONSerialization.jsonObject(with: original) as? [String: Any],
      var servers = (root[client.key] ?? [String: Any]()) as? [String: Any]
    else {
      throw ConnectionError(
        "The settings are not plain JSON. They were left untouched. Use manual setup.")
    }
    if remove {
      guard servers.removeValue(forKey: name) != nil else { return }
    } else {
      servers[name] = entry
    }
    root[client.key] = servers
    let data = try JSONSerialization.data(
      withJSONObject: root, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
    let stage = parent.appendingPathComponent(".rr-" + UUID().uuidString)
    guard fm.createFile(atPath: stage.path, contents: data, attributes: [.posixPermissions: 0o600])
    else { throw ConnectionError("Cannot create settings file.") }
    defer { try? fm.removeItem(at: stage) }
    if exists {
      guard try Data(contentsOf: file) == original else {
        throw ConnectionError("Settings changed. Retry after closing the client.")
      }
      _ = try fm.replaceItemAt(
        file, withItemAt: stage, backupItemName: nil, options: .usingNewMetadataOnly)
    } else {
      try fm.moveItem(at: stage, to: file)
    }
  }
}

struct ConnectionApproval: Identifiable {
  let id: UInt64
  let code: String
  let revision: UUID
  let scan: AdapterAction?
  let profile: String
  let serial: Bool
  let detail: String
  var referenceURL: URL? = nil

  var prompt: String {
    guard let scan else { return "Share snapshot" }
    switch scan {
    case .identify: return "Find VIN on test buses"
    case .address: return "Address scan"
    case .inspection: return "Detailed scan"
    case .media: return "Media scan"
    case .freeze, .calibration, .vin29, .obd29, .readiness29, .fault29, .cal29, .freeze29, .monitor, .telemetry29, .heater, .parking, .body: return scan.label
    default: return "Start test scan"
    }
  }

  var confirmButton: String {
    guard let scan else { return "Share" }
    if scan.usesDS2 || scan.readsObd { return "Read" }
    if scan == .identify { return "Find VIN" }
    return scan.recordsObd ? "Record" : "Start scan"
  }

  @MainActor static func ds2(in session: Session) -> Self? {
    guard !session.busy, !session.adapterActive, let r = session.request, !r.shared,
      let action = r.scanAction, action.usesDS2, session.requestedCapture == nil,
      let url = session.captureURL, session.serialReview(action) != nil
    else { return nil }
    let review = session.adapterReview(action, route: .hs29)
    return Self(
      id: r.id, code: r.code, revision: review.revision, scan: action, profile: session.title,
      serial: review.serial, detail: review.warning
        + "\n\nConfirm an independent read of this controller. Compare the code before approving. Sharing the new result requires a second approval.",
      referenceURL: url)
  }

  @MainActor func currentScan(in session: Session, serial selectedSerial: Bool) -> AdapterAction? {
    guard let scan, let r = session.request, !r.shared,
      r.id == id, r.code == code, r.scanAction == scan, session.requestedCapture == nil,
      session.unsavedLog == nil, profile == session.title, revision == session.captureRevision,
      serial == selectedSerial, !r.usesSharedTransport || serial == session.transportSerial
    else { return nil }
    if scan.usesDS2 {
      guard let fresh = Self.ds2(in: session), fresh.detail == detail, fresh.referenceURL == referenceURL
      else { return nil }
    }
    return scan
  }

  @MainActor func currentShare(in session: Session, serial selectedSerial: Bool) -> Bool {
    guard scan == nil, let r = session.request, !r.shared, r.id == id, r.code == code,
      session.canShare, profile == session.title, revision == session.captureRevision,
      serial == selectedSerial, !r.usesSharedTransport || serial == session.transportSerial
    else { return false }
    return true
  }
}

private struct ModuleRequest: View {
  @ObservedObject var s: Session
  let request: RelayRequest
  @State private var review: ReadApproval?
  @State private var confirm = false

  var body: some View {
    if s.runningRequest(request.id) && s.activeRead != nil {
      HStack {
        Text("Reading " + (s.focusSystem ?? "module") + "…")
        Spacer()
        Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopRead() }
          .disabled(s.stopping)
      }
    } else if s.moduleSources.isEmpty {
      Text("Open a saved response scan with a matching VIN from the module. Check the vehicle profile.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      Button("Go to Session") { s.page = .reader }.disabled(s.busy)
    } else {
      let sources = s.moduleSources
      HStack {
        Text(s.title)
        Spacer()
        Picker("Transport", selection: $s.transportSerial) {
          Text("Direct USB").tag(false)
          Text("USB serial").tag(true)
        }.labelsHidden().pickerStyle(.segmented).fixedSize()
      }.disabled(s.busy)
      HStack {
        Picker("Module", selection: $s.focusSystem) {
          Text("Choose a module").tag(String?.none)
          ForEach(sources, id: \.self) { source in
            Text((s.sourceIndex.uds[source]?.moduleCandidate ?? "Candidate") + " · " + source)
              .tag(Optional(source))
          }
        }.frame(maxWidth: 330, alignment: .leading)
        Spacer()
        Button("Review read…") {
          guard let checked = s.requestedRead(request.id) else {
            s.notice = "Check the selected module, saved scan and VIN before requesting a read."
            return
          }
          review = checked
          confirm = true
        }.disabled(!sources.contains(s.focusSystem ?? ""))
          .alert("Read one module · " + request.code + "?", isPresented: $confirm, presenting: review) { checked in
            Button("Cancel", role: .cancel) {}
            Button("Read") { s.readModule(checked) }
          } message: { checked in
            Text(checked.warning + "\n\nCheck the code with your client. Sharing requires separate approval.")
          }
      }.disabled(s.busy || s.adapterActive)
      Text("Isolated bench only. The saved scan stays private. Review the new log before sharing.")
        .fixedSize(horizontal: false, vertical: true).foregroundStyle(amber)
    }
  }
}

private struct ConnectionButton: View {
  let title: String
  let action: () -> Void
  var body: some View {
    Button(action: action) {
      Text(title).fontWeight(.semibold).foregroundStyle(base)
        .padding(.horizontal, 12).padding(.vertical, 6)
        .background(mint, in: RoundedRectangle(cornerRadius: 7))
    }.buttonStyle(.plain)
  }
}

private struct BoardRequest: View {
  @ObservedObject var s: Session
  let id: UInt64

  var body: some View {
    if let r = s.request, r.listen29, r.id == id {
      if s.listeningFor == id {
        Label("Listening on HS and MS in turn… Keep USB connected.", systemImage: "waveform")
      } else {
        Text("Keep the vehicle parked and close other diagnostic tools.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        Text("USB serial checks the adapter and starts its installed firmware if needed. Listen for 29-bit CAN frames for two seconds per bus. No diagnostic messages. Electrical silence is unverified.")
          .fixedSize(horizontal: false, vertical: true)
        Text("Share frame and distinct ID counts for HS and MS. The raw recording stays in Session on this Mac.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        if s.unsavedLog != nil {
          HStack {
            Text("Save or discard the current recording first.").foregroundStyle(amber)
            Spacer()
            Button("Go to Session") { s.page = .reader }.disabled(s.busy)
          }
        } else {
          HStack {
            Text("Match code " + r.code).monospacedDigit()
            Spacer()
            ConnectionButton(title: "Listen and share counts") { s.recordCAN(id, code: r.code) }
              .disabled(s.busy || s.adapterActive || s.importing)
          }
        }
      }
    } else if s.adapterActive && s.busy {
      Label(s.request?.adapterCheck == true ? "Checking adapter… Keep USB connected." :
        "Reading board information… Keep USB connected.", systemImage: "cable.connector")
    } else if let r = s.request, r.adapterCheck, r.id == id {
      Text("Unplug the vehicle end. Keep USB connected to this Mac. Close other diagnostic tools.")
        .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      Text("USB serial will read the board, start installed firmware if needed, check pin 8, then try HS and MS listen settings and filters. Each channel closes separately. No firmware update or diagnostic messages.")
        .fixedSize(horizontal: false, vertical: true)
      Text("Share board versions, status and setup result with this client. No recording, serial number or port name.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      if case .blocked(let issue) = s.boardReview {
        Text(issue).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      HStack {
        Text("Match code " + r.code).monospacedDigit()
        Spacer()
        ConnectionButton(title: "Vehicle unplugged · Run and share") {
          Task { await s.prepareBoard(id, approvedSetupCode: r.code) }
        }.disabled(s.busy || s.adapterActive || s.importing)
      }
    } else if case .confirm(let a) = s.boardReview, a.id == id {
      VStack(alignment: .leading, spacing: 12) {
        Text("Confirm board check · " + a.code).font(.headline)
        Text(a.check.warning()).fixedSize(horizontal: false, vertical: true)
        HStack {
          Text("Compare the code with your chat.").foregroundStyle(amber)
            .fixedSize(horizontal: false, vertical: true)
          Spacer()
          Button("Cancel") { s.cancelBoardReview() }
          ConnectionButton(title: "Read and share") { s.readAndShareBoard(a) }
            .disabled(s.busy || s.adapterActive)
        }
      }.task(id: a.deadline) {
        do { try await Task.sleep(until: a.deadline, clock: .continuous) } catch { return }
        s.expireBoardReview(a)
      }
    } else {
      Text("Disconnect the cable from the vehicle. Leave USB connected to this Mac.")
        .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      HStack {
        Picker("Transport", selection: $s.transportSerial) {
          Text("Direct USB").tag(false)
          Text("USB serial").tag(true)
        }.labelsHidden().pickerStyle(.segmented).frame(width: 210)
        Spacer()
        if case .preparing = s.boardReview {
          Text("Checking USB connection…")
        } else {
          Button("Review board check…") {
            Task { await s.prepareBoard(id) }
          }
        }
      }.disabled(s.busy || s.adapterActive)
      if case .blocked(let issue) = s.boardReview {
        Text(issue).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          .textSelection(.enabled)
      } else {
        Text("This request shares only the board result. It excludes any open recording.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }
    }
  }
}

private struct TimelineRequest: View {
  @ObservedObject var s: Session
  let id: UInt64
  @State private var start: TimelineStart?
  @State private var share: TimelineShare?

  var body: some View {
    if let recorded = s.timelineShare, recorded.start.id == id {
      HStack {
        Text(recorded.info.status == "stopped" ? "Stopped" : "Recorded").tagText()
        Text(recorded.summary).monospacedDigit()
        Spacer()
        Button("Show folder") { NSWorkspace.shared.open(recorded.folder) }
      }
      if recorded.info.hs == 0 || recorded.info.ms == 0 {
        Text("One bus has no recorded frames. Reception on both buses remains unverified.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      HStack {
        Text("Includes all frames and markers from this recording. Check for private data.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        Spacer()
        Button("Share recording…") { share = recorded }.disabled(s.busy)
      }.alert(item: $share) { review in
        Alert(
          title: Text("Share both CAN buses · " + review.start.code + "?"),
          message: Text(review.warning),
          primaryButton: .default(Text("Share recording")) { s.shareTimeline(review) },
          secondaryButton: .cancel())
      }
    } else if s.activeTimeline != nil && !s.runningRequest(id) {
      Text("Finish the current recording first. Only a new recording can be shared.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    } else {
      TimelinePanel(s: s, requested: true)
      if s.activeTimeline == nil {
        HStack {
          Text("Compare the code. Your open session stays private. Sharing needs separate approval.")
            .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          Spacer()
          Button("Review recording…") { start = s.timelineStart(id) }.disabled(s.busy)
        }.alert(item: $start) { review in
          Alert(
            title: Text("Record both CAN buses · " + review.code + "?"),
            message: Text(review.warning),
            primaryButton: .default(Text("Choose folder…")) {
              s.recordBoth(serial: review.serial, approved: review)
            }, secondaryButton: .cancel())
        }
      }
    }
  }
}

private struct AppRequests: View {
  @ObservedObject var s: Session
  let copyRecording: (() -> Void)?
  @State private var approval: ConnectionApproval?
  @State private var measurement: MeasurementReview?
  @State private var scanSerial = false
  private var transport: Binding<Bool> {
    s.request?.usesSharedTransport == true ? $s.transportSerial : $scanSerial
  }
  private var serial: Bool { transport.wrappedValue }
  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      HStack {
        Text("Session requests").font(.headline)
        Spacer()
        Picker("Session requests", selection: Binding(get: { s.requestAccess }, set: s.setRequestAccess)) {
          ForEach(RequestAccess.allCases, id: \.self) { Text($0.rawValue).tag($0) }
        }.pickerStyle(.segmented).labelsHidden().fixedSize()
      }
      if !s.listenerProblem.isEmpty {
        HStack {
          Text("Can’t receive requests. " + s.listenerProblem)
            .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          if s.remembersRequests { Button("Retry connection") { s.retryListener() } }
        }
      }
      if !s.loginProblem.isEmpty {
        VStack(alignment: .leading, spacing: 6) {
          Text(s.loginProblem).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          HStack {
            Button("Open Login Items…") { SMAppService.openSystemSettingsLoginItems() }
            if s.canRetryLogin { Button("Retry login item") { s.updateLoginItem() } }
          }
        }
      } else if s.request == nil {
        Text(s.remembersRequests
          ? "Opens at login. Each new request still needs your approval."
          : "Choose Remember to open RR Diagnostics at login. Each request still needs approval.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }
      if let r = s.request {
        HStack {
          Text(r.code).tagText(r.shared ? mint : amber)
          if r.listen29 {
            Text(r.shared ? "CAN counts shared" : "Listen to both CAN buses").bold()
          } else if r.board {
            Text(r.shared ? "Board result shared" :
              r.adapterCheck ? "Check disconnected adapter" : "Check adapter firmware").bold()
          } else if r.timeline {
            Text(r.shared ? "Recording shared" : s.timelineShare != nil
              ? "Review CAN recording" : "Record both CAN buses").bold()
          } else if !r.moduleRead.isEmpty && !r.shared && !s.canShare {
            Text(r.moduleRead == "parts" ? "Read module part numbers" : "Read faults and snapshots").bold()
          } else if let action = r.scanAction, !r.shared && !s.canShare {
            Text(action == .survey ? "New two-bus scan" : action.label).bold()
          } else {
            Text(
              r.shared
                ? "Snapshot shared"
                : r.measurement != nil && !s.canShare ? "New SDD recording" : "Share a snapshot"
            ).bold()
          }
          Spacer()
          Button(r.shared ? "Revoke" : s.listeningFor == r.id ? "Stop" : "Decline") { s.decline(r.id) }
        }
        if r.shared {
          if r.board, let summary = s.sharedBoardSummary {
            Text(summary).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
          }
          Text(
            "Access ends after 15 minutes. Revoking stops future reads. Your client may retain results."
          ).foregroundStyle(.secondary)
        } else if r.board {
          BoardRequest(s: s, id: r.id).id(r.id)
        } else if r.timeline {
          TimelineRequest(s: s, id: r.id).id(r.id)
        } else if s.canShare {
          if s.capture?.vinSearch != nil {
            Text("Sharing includes the full VIN. Compare it with the vehicle first.")
              .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          }
          if !r.moduleRead.isEmpty {
            Text((r.moduleRead == "parts" ? "Part numbers" : "Faults and snapshots") + " · "
              + (s.capture?.packets.first?.source ?? "") + " · Includes VIN")
              .foregroundStyle(amber)
          }
          if let action = r.scanAction, action.usesDS2 {
            Text(action.label + " · " + s.title + " · Includes VIN and controller identification")
              .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          }
          HStack {
            Text(s.fileName).lineLimit(1).truncationMode(.middle)
            Text(s.raw ? "Raw CAN" : "Responses").tagText()
            Spacer()
            Button("Inspect") { s.page = r.address || !r.moduleRead.isEmpty ? .systems : (r.telemetry || r.telemetry29) ? .signals : (r.freeze || r.freeze29 || r.fault29) ? .faults : .reader }
            Button("Share snapshot…") {
              approval = ConnectionApproval(
                id: r.id, code: r.code, revision: s.captureRevision, scan: nil, profile: s.title,
                serial: serial,
                detail: "Share the full log for " + s.fileName
                  + " with this local client? "
                  + (s.capture?.vinSearch != nil ? "This shares the full VIN. " : "It may contain VINs and private data. ")
                  + "Your client may send results to a provider. Compare the code before approving."
              )
            }.disabled(s.busy)
          }
        } else if !r.moduleRead.isEmpty {
          ModuleRequest(s: s, request: r).id(r.id)
        } else if s.runningRequest(r.id) && s.activeDS2 != nil {
          HStack {
            Text("Reading DS2 fault memory on pin 8…")
            Spacer()
            Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopDS2() }
              .disabled(s.stopping)
          }
        } else if s.runningRequest(r.id) && s.activeMonitor != nil {
          HStack {
            Text("Recording · \(s.pendingReadings.count) samples")
            Spacer()
            Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopMonitor() }.disabled(
              s.stopping)
          }
        } else if let m = r.measurement {
          if s.unsavedLog != nil {
            Button("Save or discard the current log in Session…") { s.page = .reader }
          } else if let review = s.measurementReview(requestID: r.id) {
            HStack {
              Text(s.title)
              Picker("Transport", selection: $s.transportSerial) {
                Text("Direct USB").tag(false)
                Text("USB serial").tag(true)
              }.labelsHidden().pickerStyle(.segmented).frame(width: 210)
              Spacer()
              Button("Review recording…") { measurement = review }
            }
            Text(review.option.module + " · " + review.option.source).font(.headline)
            MonitorReadings(options: review.options)
            Text("Isolated bench only. Compare the code before approving.").foregroundStyle(amber)
          } else {
            Text(
              "Request for \(m.year) · \(m.engine) is unavailable. Check the selected profile, VIN, library and adapter activity."
            ).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          }
        } else if r.scanAction == nil {
          Text("No capture was open. Decline, open a session and request it again.")
            .foregroundStyle(amber)
        } else if s.runningRequest(r.id) && s.activeSurvey != nil {
          HStack {
            if r.vin29 {
              Text("Reading 29-bit OBD VIN · \(s.surveyStep) of 4")
            } else if r.freeze29 {
              Text("Reading 29-bit freeze frame 00…")
            } else if r.cal29 {
              Text("Reading 29-bit calibration IDs…")
            } else if r.fault29 {
              Text("Reading 29-bit OBD faults…")
            } else if r.readiness29 {
              Text("Reading 29-bit OBD readiness…")
            } else if r.obd29 {
              Text("Reading 29-bit emissions…")
            } else if r.calibration {
              Text("Reading OBD calibration IDs…")
            } else if r.freeze {
              Text("Reading OBD freeze frame 00…")
            } else {
              let count = r.vinSearch ? vinSearchRoutes().count : (r.scanAction?.routes(year: s.profile.year).count ?? 0)
              Text("Scanning · \(s.surveyStep) of \(count)")
            }
            Spacer()
            Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopSurvey() }.disabled(
              s.stopping)
          }
          SurveyActivity(lines: s.surveyActivity)
        } else if s.unsavedLog != nil {
          Button("Save or discard the current log in Session…") { s.page = .reader }
        } else if let action = r.scanAction, action.scansModules, action.routes(year: s.profile.year).isEmpty {
          Text(action.unsupportedYear).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        } else if let action = r.scanAction {
          let ds2Review = s.serialReview(action)
          HStack {
            Text(r.vin29 ? "VIN only · HS 29-bit" : r.vinSearch ? "VIN only · HS and MS" : s.title)
            Picker("Transport", selection: transport) {
              Text("Direct USB").tag(false)
              Text("USB serial").tag(true)
            }.labelsHidden().pickerStyle(.segmented).frame(maxWidth: 218).disabled(s.busy)
            Spacer()
            Button(r.vinSearch ? "Review VIN search…" : (action.readsObd || action.usesDS2) ? "Review read…"
              : action.recordsObd ? "Review recording…" : "Review scan…") {
              if action.usesDS2 {
                approval = ConnectionApproval.ds2(in: s)
                return
              }
              approval = ConnectionApproval(
                id: r.id, code: r.code, revision: s.captureRevision, scan: action, profile: s.title,
                serial: serial,
                detail: (action.identifiesVehicle ? "" : s.title + " · ")
                  + action.warning(.hs29, serial: serial, year: s.profile.year))
            }.disabled(s.busy || (action.usesDS2 && ds2Review == nil))
          }
          if action.usesDS2 {
            Text(action.detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            DS2ReferencePanel(s: s, action: action, review: ds2Review)
          } else if action == .address || action == .inspection || action == .media || action.readsObd || action.recordsObd {
            Text(action.detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          }
          Text(action.usesDS2
            ? "Compare the code. Your reference stays private. Sharing results requires separate approval."
            : "Isolated test buses only. Compare the code. Results need a second approval.")
            .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        }
      } else if s.listening, let copyRecording {
        HStack {
          Text("For an isolated bench, ask your client to record both CAN buses.")
            .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          Spacer()
          Button("Copy recording request", action: copyRecording)
        }
      } else if s.listening {
        Text("Waiting for a local client. Check the request code before approving.").foregroundStyle(.secondary)
      }
    }.card()
      .onAppear { s.refreshLoginItem() }
      .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
        s.refreshLoginItem()
      }
      .sheet(item: $measurement) {
      MeasurementConfirmation(s: s, review: $0)
    }.alert(item: $approval) { a in
      Alert(
        title: Text(a.prompt + " · " + a.code + "?"),
        message: Text(a.detail),
        primaryButton: .default(Text(a.confirmButton)) {
          if a.scan != nil {
            guard let action = a.currentScan(in: s, serial: serial) else {
              s.notice = "The setup or request changed. Review the scan again."
              return
            }
            s.runAdapter(action, route: .hs29, serial: a.serial, requestID: a.id, ds2Approval: action.usesDS2 ? a : nil)
          } else {
            guard a.currentShare(in: s, serial: serial) else {
              s.notice = "The setup or request changed. Review the snapshot again."
              return
            }
            s.share(a.id, revision: a.revision)
          }
        }, secondaryButton: .cancel())
    }
  }
}

struct ConnectionView: View {
  @ObservedObject var s: Session
  @State private var client: Client
  init(s: Session, initialClient: Client = .codex, initialUSB: Bool = false) {
    _identifyUSB = State(initialValue: initialUSB)
    self.s = s
    _client = State(initialValue: initialClient)
  }
  private enum Mode { case app, file, off }
  @State private var mode = Mode.app
  var sharing: Bool { mode == .file && s.captureURL != nil }
  @State private var identifyUSB = false
  @State private var shareSDD = false
  @State private var approvedSummary: UUID?
  @State private var approvedAfter: UUID?
  @State private var running = false
  @State private var status = ""
  @State private var confirmation = false
  @State private var removing = false
  var setup: Connection {
    var args =
      mode == .app
      ? ["--app"]
      : sharing ? s.captureURL.map { [s.raw ? "--raw" : "--capture", $0.path] } ?? [] : []
    if mode == .app && identifyUSB { args.append("--usb") }
    args += s.configuration.sharingArguments(approved: approvedSummary, approvedAfter: approvedAfter)
    if shareSDD && s.sdd != nil { args += ["--sdd", s.libraryURL.path] }
    return Connection(
      client: client,
      helper: Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/rr-mcp").path,
      args: args)
  }
  private var configurationPermission: String {
    guard !removing, setup.args.contains("--ccf") else { return "" }
    let scope = setup.args.contains("--ccf-after")
      ? "Read both configuration summaries and share the first summary and their differences"
      : "Share this exact configuration summary"
    return scope + " at every launch, even with the app closed. Settings may contain private information. Remove access in setup and restart the client to revoke. "
  }
  func run(checkOnly: Bool) {
    let config = setup
    let remove = removing && !checkOnly
    running = true
    status = "Checking local server…"
    Task {
      defer { running = false }
      do {
        let count = try await Task.detached {
          let count = remove ? 0 : try config.check()
          if !checkOnly { try config.install(remove: remove) }
          return count
        }.value
        if checkOnly {
          status = "Local server ready · \(count) tools"
        } else {
          status =
            (remove ? "Configuration removed." : "Configured · \(count) tools.")
            + (config.client == .persist
              ? (remove
                ? " Stop Mac access to close existing connections." : " Use mcp_tools on this Mac.")
              : " Restart \(config.client.rawValue) to apply.")
        }
      } catch { status = error.localizedDescription }
    }
  }
  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 16) {
        AppRequests(s: s, copyRecording: mode == .app ? { copy(setup.timelinePrompt) } : nil)
        VStack(alignment: .leading, spacing: 16) {
          Text("Connect an AI client").font(.title3.bold())
          Picker("Client", selection: $client) {
            ForEach(Client.allCases, id: \.self) { c in Text(c.rawValue).tag(c) }
          }.pickerStyle(.segmented).labelsHidden()
          if client == .persist {
            Text(
              "Claude-Persist reads ~/.claude.json on this Mac. Claude Code can also use this entry. Chats with Mac access may share the same session and send results to a provider."
            ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          } else {
            Text(
              "RR Diagnostics runs locally. Your client can send tool results to its AI provider."
            )
            .foregroundStyle(.secondary)
          }
          Divider()
          if let file = s.configuration.url {
            Toggle("Share this configuration summary", isOn: Binding(
              get: { approvedSummary == s.configuration.id },
              set: {
                approvedSummary = $0 ? s.configuration.id : nil
                if !$0 { approvedAfter = nil }
              }
            ))
            Text(file.lastPathComponent + " · Applies at each launch until you update setup. Clearing the view keeps this grant.")
              .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if let pair = s.configuration.pair {
              Toggle("Also share the comparison with " + pair.url.lastPathComponent, isOn: Binding(
                get: { approvedAfter == pair.id && approvedSummary == s.configuration.id },
                set: { approvedAfter = $0 ? pair.id : nil }
              )).disabled(approvedSummary != s.configuration.id)
            }
          }
          if s.sdd != nil {
            Toggle("Allow lookups in the imported SDD library", isOn: $shareSDD)
          }
          Picker("Session", selection: $mode) {
            Text("Ask in app").tag(Mode.app)
            Text("File on launch").tag(Mode.file)
            Text("No session").tag(Mode.off)
          }.pickerStyle(.segmented)
          if mode == .app {
            Toggle("Allow USB identification on request", isOn: $identifyUSB)
          }
          if mode == .file {
            Text(
              s.captureURL.map {
                "Each launch reads " + $0.lastPathComponent + ", which may include VINs."
              } ?? "Open a file or save a log first. Until then no capture is attached."
            ).foregroundStyle(amber)
          }
          HStack {
            ConnectionButton(title: "Set up \(client.rawValue)…") {
              removing = false
              confirmation = true
            }
            Button("Test server") { run(checkOnly: true) }
            Spacer()
            Button("Remove…") {
              removing = true
              confirmation = true
            }
          }
          if !status.isEmpty { Text(status).foregroundStyle(mint).textSelection(.enabled) }
        }.card().disabled(running)
        VStack(alignment: .leading, spacing: 12) {
          Text(client == .persist ? "Use in Claude-Persist" : "Manual setup").font(.headline)
          Text(
            client == .persist
              ? "Enable Mac access in Claude-Persist. Paste the request into a trusted chat and review each permission on this Mac."
              : "Copy the settings for another client or review them before installing. Restart the client after any change."
          ).foregroundStyle(.secondary)
          HStack {
            Button("Copy JSON") { copy(setup.json) }
            if client == .persist {
              Button("Copy chat request") { copy(setup.persistPrompt) }
              Text(setup.name).tagText()
            } else {
              Button("Copy Codex command") {
                let quote: (String) -> String = {
                  "'" + $0.replacingOccurrences(of: "'", with: "'\\''") + "'"
                }
                copy(
                  "codex mcp add rr-diagnostics -- "
                    + ([setup.helper] + setup.args).map(quote).joined(separator: " "))
              }
            }
          }
          if setup.args.contains("--usb") {
            HStack {
              Button("Copy USB request") { copyRequest(setup.usbPrompt) }
              Button("Copy CAN request") { copyRequest(setup.listenPrompt) }
            }
          }
          Text("AI requests need approval. No ECU writes.").foregroundStyle(amber)
        }.card()
      }
    }.alert(
      removing ? "Remove RR Diagnostics?" : "Configure \(client.rawValue)?",
      isPresented: $confirmation
    ) {
      Button("Cancel", role: .cancel) {}
      Button(removing ? "Remove" : "Apply") { run(checkOnly: false) }
    } message: {
      Text(
        "This will " + (removing ? "remove" : "add or replace")
          + " the " + setup.name + " entry in "
          + (client == .persist
            ? "~/.claude.json for Claude-Persist and Claude Code. Close Claude Code first. "
            : client.rawValue + ". ")
          + (!removing && setup.args.contains("--usb")
            ? "The helper can report numeric USB details of a possible adapter or one newly attached device on request, even with RR Diagnostics closed. Reading adapter versions or listening to CAN and sharing counts requires separate approval in the app. "
            : "")
          + (!removing && sharing ? "The selected file will be read at every startup. " : "")
          + configurationPermission
          + (!removing && shareSDD
            ? "The AI provider may receive fault definitions, workshop text and measurements from the library, including future imports. Share only if authorized."
            : ""))
    }.onChange(of: client) { _, _ in
        status = ""
        approvedSummary = nil
        approvedAfter = nil
      }
      .onChange(of: approvedSummary) { _, _ in status = "" }
      .onChange(of: approvedAfter) { _, _ in status = "" }
      .onChange(of: s.configuration.pair?.id) { _, _ in
        approvedAfter = nil
        status = ""
      }
      .onChange(of: s.configuration.id) { _, _ in
        approvedSummary = nil
        approvedAfter = nil
        status = ""
      }.onChange(of: shareSDD) { _, _ in status = "" }
      .onChange(of: identifyUSB) { _, _ in status = "" }
      .onChange(of: mode) { _, _ in status = "" }
  }
  func copyRequest(_ text: String) {
    copy(text)
    if !s.listening { status = "Copied. Choose Remember or Allow until quit to review a request." }
  }
  func copy(_ text: String) {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    status = "Copied to the clipboard."
  }
}
