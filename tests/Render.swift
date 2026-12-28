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
    s.capture = analyze(log: try String(contentsOfFile: "tests/sample.log", encoding: .utf8))
    precondition(s.capture?.responders.count == 3)
    s.example = true
    s.counts = s.capture!.packets.reduce(into: [:]) { $0[$1.source, default: 0] += 1 }
    s.selectedSource = "can0 7E8"
    s.usb = usbInventory()
    s.vin = "SALLMAM738A123456"
    for w in [960, 1380] {
      for (idx, p) in Page.allCases.enumerated() {
        s.page = p
        if p == .reader { s.query = "P132B" }
        let host = NSHostingView(
          rootView: Desk(s: s).frame(width: CGFloat(w), height: 720).environment(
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
