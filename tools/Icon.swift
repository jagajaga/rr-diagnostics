import AppKit

let path = "out/RRDiagnostics.iconset"
try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
  for scale in 1...2 {
    let n = size * scale
    let bitmap = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: n, pixelsHigh: n, bitsPerSample: 8, samplesPerPixel: 4,
      hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    let context = NSGraphicsContext.current!.cgContext
    context.scaleBy(x: CGFloat(n) / 1024, y: CGFloat(n) / 1024)
    NSColor(srgbRed: 0.09, green: 0.15, blue: 0.16, alpha: 1).setFill()
    NSBezierPath(
      roundedRect: NSRect(x: 92, y: 92, width: 840, height: 840), xRadius: 192, yRadius: 192
    ).fill()
    let ridge = NSBezierPath()
    ridge.move(to: NSPoint(x: 218, y: 365))
    for (x, y) in [
      (388, 613), (463, 511), (590, 706), (807, 365), (598, 365), (544, 282), (462, 407),
      (386, 365), (218, 365),
    ] {
      ridge.line(to: NSPoint(x: x, y: y))
    }
    ridge.lineJoinStyle = .round
    ridge.lineWidth = 44
    NSColor(srgbRed: 0.51, green: 0.88, blue: 0.76, alpha: 1).setStroke()
    ridge.stroke()
    NSGraphicsContext.restoreGraphicsState()
    let name = "icon_\(size)x\(size)" + (scale == 1 ? "" : "@2x") + ".png"
    try bitmap.representation(using: .png, properties: [:])!.write(
      to: URL(fileURLWithPath: path + "/" + name))
  }
}
