// Draw the artwork at build time with macOS fonts. Finder supplies both
// draggable objects, their localized names and the shortcut badge.
import AppKit

let args = CommandLine.arguments
guard args.count == 8, let width = Double(args[4]), let height = Double(args[5]),
      let iconY = Double(args[6]), let iconX = Double(args[7]) else {
    fatalError("Expected destination, brand pixels, version and Finder geometry")
}
let folder = URL(fileURLWithPath: args[1], isDirectory: true)
let pixels = try Data(contentsOf: URL(fileURLWithPath: args[2]))
guard pixels.count == 128 * 128 * 4,
      let provider = CGDataProvider(data: pixels as CFData),
      let space = CGColorSpace(name: CGColorSpace.sRGB),
      let pointer = CGImage(width: 128, height: 128, bitsPerComponent: 8, bitsPerPixel: 32,
          bytesPerRow: 512, space: space, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
          provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
else { fatalError("Missing Omni Arrow artwork") }

func color(_ rgb: Int, _ opacity: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: opacity)
}

let blue = color(0x205cf5), ink = color(0x162340), secondary = color(0x435777)
let rule = color(0xdbe4f3)
func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> CGRect {
    CGRect(x: x, y: height - y - h, width: w, height: h)
}

func dot(_ x: CGFloat, _ y: CGFloat, _ radius: CGFloat, _ fill: NSColor) {
    fill.setFill()
    NSBezierPath(ovalIn: rect(x - radius, y - radius, radius * 2, radius * 2)).fill()
}

// All coordinates below use Finder points, measured from the top left.
func label(_ value: String, x: CGFloat, y: CGFloat, size: CGFloat, weight: NSFont.Weight,
           tint: NSColor, maxWidth: CGFloat, family: String? = nil, anchor: CGFloat = 0) {
    let font = family.flatMap { NSFont(name: $0, size: size) } ?? NSFont.systemFont(ofSize: size, weight: weight)
    let line = NSAttributedString(string: value, attributes: [.font: font, .foregroundColor: tint])
    let bounds = line.size()
    let left = x - anchor * bounds.width
    precondition(bounds.width <= maxWidth && left >= 0 && left + bounds.width <= width, "DMG label overflow: " + value)
    line.draw(at: NSPoint(x: left, y: height - y - bounds.height / 2))
}

func paint(scale: Int) throws {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(width) * scale,
        pixelsHigh: Int(height) * scale, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
        isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: bitmap)!
    NSGraphicsContext.saveGraphicsState()
    defer { NSGraphicsContext.restoreGraphicsState() }
    NSGraphicsContext.current = context
    let cg = context.cgContext
    cg.scaleBy(x: CGFloat(scale), y: CGFloat(scale))
    cg.interpolationQuality = .high
    NSColor.white.setFill()
    rect(0, 0, width, height).fill()
    cg.draw(pointer, in: rect(23, 11, 40, 40))
    label("Omni Arrow", x: 67, y: 31, size: 20, weight: .semibold, tint: ink, maxWidth: 170)
    label("v" + args[3], x: width - 30, y: 31, size: 14, weight: .medium, tint: secondary, maxWidth: 155, anchor: 1)

    let middle = width / 2
    let top: CGFloat = 62, bottom = height - 128
    color(0xf5f8fe).setFill()
    rect(0, top, width, bottom - top).fill()
    for y in stride(from: top + 13, to: bottom - 5, by: 20) {
        for x in stride(from: CGFloat(16), to: width, by: 20) {
            let nearLabel = min(abs(x - iconX), abs(x - (width - iconX))) < 102 && y > iconY + 50
            if !nearLabel { dot(x, y, 1, color(0xd4e0f6)) }
        }
    }
    rule.setFill()
    for y in [top, bottom] { rect(0, y, width, 1).fill() }
    // Echo the three trailing dots of the product mark. The single arrow
    // spans only the space between Finder's two native hit targets.
    for (index, radius) in [2.0, 2.8, 3.6].enumerated() {
        dot(middle - 75 + CGFloat(index * 15), iconY, radius, color(0x205cf5, 0.36 + CGFloat(index) * 0.22))
    }
    blue.setStroke()
    let arrow = NSBezierPath()
    arrow.lineCapStyle = .round
    arrow.lineJoinStyle = .round
    arrow.lineWidth = 5
    arrow.move(to: NSPoint(x: middle - 29, y: height - iconY))
    arrow.line(to: NSPoint(x: middle + 71, y: height - iconY))
    arrow.move(to: NSPoint(x: middle + 54, y: height - iconY + 18))
    arrow.line(to: NSPoint(x: middle + 72, y: height - iconY))
    arrow.line(to: NSPoint(x: middle + 54, y: height - iconY - 18))
    arrow.stroke()

    let steps = [
        ("将左侧图标拖到右侧文件夹", "Drag the app into the folder.", "左のアイコンを右のフォルダへドラッグ"),
        ("从「应用程序」打开", "Open it from Applications.", "「アプリケーション」から開く")
    ]
    for (i, text) in steps.enumerated() {
        let left = CGFloat(i) * middle + 28, line = left + 37, room = middle - 76
        dot(left + 13, bottom + 36, 13, color(0xe9f0ff))
        label(String(i + 1), x: left + 13, y: bottom + 36, size: 15, weight: .bold, tint: blue, maxWidth: 20, anchor: 0.5)
        label(text.0, x: line, y: bottom + 36, size: 17, weight: .semibold, tint: ink, maxWidth: room, family: "PingFangSC-Semibold")
        label(text.1, x: line, y: bottom + 66, size: 15, weight: .medium, tint: secondary, maxWidth: room)
        label(text.2, x: line, y: bottom + 92, size: 14, weight: .regular, tint: secondary, maxWidth: room, family: "HiraginoSans-W4")
    }
    bitmap.size = NSSize(width: width, height: height)
    let filename = scale == 1 ? "guide.png" : "guide@2x.png"
    let png = bitmap.representation(using: .png, properties: [:])!
    try png.write(to: folder.appendingPathComponent(filename), options: .withoutOverwriting)
}
try paint(scale: 1)
try paint(scale: 2)
