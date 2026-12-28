import Foundation

// Run only with an isolated home and the synthetic survey recording.
@main struct PersistTest {
  @MainActor static func main() throws {
    let fm = FileManager.default
    let home = URL(fileURLWithPath: "/tmp/rr-" + UUID().uuidString)
    try fm.createDirectory(
      at: home, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    defer { try? fm.removeItem(at: home) }
    let s = Session(loadLibrary: false)
    let log = try String(contentsOfFile: "tests/survey.log", encoding: .utf8)
    s.adopt(analyze(log: log), rawMode: false, log: log, synthetic: true)
    s.allowRequests(true, home: home)
    precondition(s.listening)
    defer { s.allowRequests(false) }
    let args = CommandLine.arguments
    let config = Connection(client: .persist, helper: args[1], args: ["--app", "--usb"])
    try config.install(home: home)
    let process = Process()
    process.executableURL = URL(fileURLWithPath: args[2])
    process.environment = ["HOME": home.path, "PATH": "/usr/bin:/bin"]
    process.arguments = ["-Duser.home=" + home.path, "-cp", args[3], "Persist"]
    try process.run()
    defer { if process.isRunning { process.terminate() } }
    let until = Date().addingTimeInterval(30)
    var declined = false
    var declinedTimeline = false
    var approved = false
    while process.isRunning && Date() < until {
      s.refreshRequest()
      if !declined, fm.fileExists(atPath: home.appendingPathComponent("board-denied").path) {
        precondition(s.request?.board != true && !s.busy && !s.adapterActive && s.unsavedLog == log)
        declined = true
      }
      if !declined, let r = s.request, r.board,
        let data = try? Data(contentsOf: home.appendingPathComponent("board.json")),
        let message = try? JSONSerialization.jsonObject(with: data) as? [String: String],
        message["code"] == r.code, message["action"] == "board"
      {
        precondition(!s.canShare && !s.busy && !s.adapterActive && s.unsavedLog == log)
        s.decline(r.id)
        declined = true
      }
      if declined, !declinedTimeline, let r = s.request, r.timeline,
        let data = try? Data(contentsOf: home.appendingPathComponent("timeline.json")),
        let message = try? JSONSerialization.jsonObject(with: data) as? [String: String],
        message["code"] == r.code, message["action"] == "timeline"
      {
        precondition(!s.canShare && s.timelineStart(r.id) != nil && s.unsavedLog == log)
        s.decline(r.id)
        declinedTimeline = true
      }
      if declinedTimeline, !approved, let r = s.request, !r.board, !r.survey, !r.timeline,
        let data = try? Data(contentsOf: home.appendingPathComponent("pending.json")),
        let message = try? JSONSerialization.jsonObject(with: data) as? [String: String],
        message["code"] == r.code, message["action"] == "current"
      {
        precondition(s.example && s.unsavedLog == log)
        s.share(r.id, revision: s.captureRevision)
        approved = true
      }
      Thread.sleep(forTimeInterval: 0.01)
    }
    if process.isRunning { process.terminate() }
    process.waitUntilExit()
    s.refreshRequest()
    precondition(declined && declinedTimeline && approved && process.terminationStatus == 0 && s.request == nil)
    try config.install(home: home, remove: true)
  }
}
