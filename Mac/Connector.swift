import SwiftUI

enum Client: String, CaseIterable {
  case codex = "Codex"
  case cursor = "Cursor"
  case desktop = "Claude Desktop"
  case vscode = "VS Code"
  var config: String? {
    switch self {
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
  static let name = "rr-diagnostics"
  var entry: [String: Any] {
    var value: [String: Any] = ["command": helper, "args": args]
    if client == .vscode { value["type"] = "stdio" }
    return value
  }
  var json: String {
    let data = try? JSONSerialization.data(
      withJSONObject: [client.key: [Self.name: entry]],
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
        remove ? ["mcp", "remove", Self.name] : ["mcp", "add", Self.name, "--", helper] + args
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
      guard servers.removeValue(forKey: Self.name) != nil else { return }
    } else {
      servers[Self.name] = entry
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

struct ConnectionView: View {
  @ObservedObject var s: Session
  @State private var client = Client.codex
  @State private var sharing = false
  @State private var shareSDD = false
  @State private var running = false
  @State private var status = ""
  @State private var confirmation = false
  @State private var removing = false
  var setup: Connection {
    var args = sharing ? s.captureURL.map { [s.raw ? "--raw" : "--capture", $0.path] } ?? [] : []
    if shareSDD && s.sdd != nil { args += ["--sdd", s.libraryURL.path] }
    return Connection(
      client: client,
      helper: Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/rr-mcp").path,
      args: args)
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
            + " Restart \(config.client.rawValue) to apply."
        }
      } catch { status = error.localizedDescription }
    }
  }
  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 16) {
        VStack(alignment: .leading, spacing: 16) {
          Text("Connect an AI client").font(.title3.bold())
          Picker("Client", selection: $client) {
            ForEach(Client.allCases, id: \.self) { c in Text(c.rawValue).tag(c) }
          }.pickerStyle(.segmented).labelsHidden()
          Text("RR Diagnostics runs locally. Your client can send tool results to its AI provider.")
            .foregroundStyle(.secondary)
          Divider()
          if s.sdd != nil {
            Toggle("Allow lookups in the imported SDD library", isOn: $shareSDD)
          }
          Toggle("Share this session on launch", isOn: $sharing).disabled(s.captureURL == nil)
          if let url = s.captureURL {
            Text(
              sharing
                ? "Each launch reads \(url.lastPathComponent), which may include VINs."
                : "No capture will be attached to this setup."
            ).foregroundStyle(.secondary)
          } else {
            Text("Open a file or save a CAN log in Session before sharing it.")
              .foregroundStyle(.secondary)
          }
          HStack {
            Button {
              removing = false
              confirmation = true
            } label: {
              Text("Set up \(client.rawValue)…").fontWeight(.semibold).foregroundStyle(base)
                .padding(.horizontal, 12).padding(.vertical, 6).background(
                  mint, in: RoundedRectangle(cornerRadius: 7))
            }.buttonStyle(.plain)
            Button("Test server") { run(checkOnly: true) }
            Spacer()
            Button("Remove…") {
              removing = true
              confirmation = true
            }
          }
          if !status.isEmpty { Text(status).foregroundStyle(mint).textSelection(.enabled) }
        }.card()
        VStack(alignment: .leading, spacing: 12) {
          Text("Manual setup").font(.headline)
          Text(
            "Copy the settings for another client or review them before installing. Restart the client after any change."
          ).foregroundStyle(.secondary)
          HStack {
            Button("Copy JSON") { copy(setup.json) }
            Button("Copy Codex command") {
              let quote: (String) -> String = {
                "'" + $0.replacingOccurrences(of: "'", with: "'\\''") + "'"
              }
              copy(
                "codex mcp add rr-diagnostics -- "
                  + ([setup.helper] + setup.args).map(quote).joined(separator: " "))
            }
          }
          Text("Offline data only · no ECU writes").foregroundStyle(amber)
        }.card()
      }.disabled(running)
    }.alert(
      removing ? "Remove RR Diagnostics?" : "Configure \(client.rawValue)?",
      isPresented: $confirmation
    ) {
      Button("Cancel", role: .cancel) {}
      Button(removing ? "Remove" : "Apply") { run(checkOnly: false) }
    } message: {
      Text(
        "This will " + (removing ? "remove" : "add or replace")
          + " the rr-diagnostics entry in \(client.rawValue). "
          + (!removing && sharing ? "The selected file will be read at every startup. " : "")
          + (!removing && shareSDD
            ? "The AI provider may receive fault descriptions and possible causes. Share only if authorized."
            : ""))
    }.onChange(of: client) { _, _ in status = "" }.onChange(of: shareSDD) { _, _ in status = "" }
      .onChange(of: sharing) { _, _ in status = "" }
  }
  func copy(_ text: String) {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    status = "Copied to the clipboard."
  }
}
