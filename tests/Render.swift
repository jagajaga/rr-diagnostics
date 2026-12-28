import SwiftUI

@main struct Check {
  @MainActor static func main() throws {
    _ = NSApplication.shared
    try testConnection()
    let s = Session()
    print(usbInventory())
    precondition(s.live.modules[0].name == "3.6 TDV8")
    s.recording = true
    s.tick()
    precondition(s.count == 1)
    s.recording = false
    precondition(s.report.contains("P132B"))
    precondition(s.count == 1)
    let fixture = try String(contentsOfFile: "tests/sample.log", encoding: .utf8)
    s.adopt(inspectLog(log: fixture, raw: true), rawMode: true, log: fixture)
    precondition(s.raw && s.unsavedLog == fixture && s.captureURL == nil)
    precondition(s.counts["can0 7E8"] == 7 && s.capture?.faults.isEmpty == true)
    precondition(jlrCapture(operation: "obd", confirmed: false).log.isEmpty)
    precondition(AdapterAction.obd.warning.contains("7DF"))
    precondition(!AdapterAction.board.usesCAN && AdapterAction.listen.usesCAN)
    s.adopt(
      analyze(log: fixture), rawMode: false, url: URL(fileURLWithPath: "tests/sample.log"),
      synthetic: true)
    precondition(!s.raw && s.unsavedLog == nil && s.captureURL != nil)
    precondition(s.capture?.responders.count == 3)
    s.selectedSource = "can0 7E8"
    s.usb = usbInventory()
    s.vin = "SALLMAM738A123456"
    for w in [960, 1380] {
      for (idx, p) in (Page.allCases + [.adapter, .reader]).enumerated() {
        let demo = idx >= Page.allCases.count
        if demo {
          s.adopt(analyze(log: fixture), rawMode: false, log: fixture, synthetic: true)
          s.usb = "Synthetic scan · 7DF [03] · 7E8 no decoded reply · 7E9 answered"
        } else if idx == 0 {
          s.adopt(
            analyze(log: fixture), rawMode: false, url: URL(fileURLWithPath: "tests/sample.log"),
            synthetic: true)
          s.usb = usbInventory()
        }
        s.page = p
        if p == .reader { s.query = "P132B" }
        let host = NSHostingView(
          rootView: Desk(s: s, action: demo ? .scan : .bench).frame(width: CGFloat(w), height: 720)
            .environment(
              \.colorScheme, .dark))
        let window = NSWindow(
          contentRect: NSRect(x: 0, y: 0, width: w, height: 720), styleMask: [.borderless],
          backing: .buffered, defer: false)
        window.appearance = NSAppearance(named: .darkAqua)
        window.contentView = host
        window.display()
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.14))
        host.layoutSubtreeIfNeeded()
        let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds)!
        host.cacheDisplay(in: host.bounds, to: rep)
        print(w, idx, host.bounds, rep.pixelsWide)
        precondition(Int(host.bounds.width) == w)
        try rep.representation(using: .png, properties: [:])!.write(
          to: URL(fileURLWithPath: "out/\(w)-\(idx).png"))
      }
    }
  }
}
