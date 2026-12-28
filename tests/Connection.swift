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
  for client in [Client.desktop, .cursor, .vscode] {
    let c = Connection(
      client: client, helper: executable, args: ["--raw", "/tmp/with a space.log"])
    let file = root.appendingPathComponent(client.config!)
    try c.install(home: root)
    let initial = try Data(contentsOf: file)
    let raw = try JSONSerialization.jsonObject(with: initial) as! [String: Any]
    precondition(raw[client.key] != nil)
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
