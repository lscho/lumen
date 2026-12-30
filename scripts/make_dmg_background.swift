import AppKit
import Foundation

// Renders a Retina DMG background at 660x400 pt (1320x800 px @2x).
// Icon positions in create_macos_dmg.sh:
//   Lumen.app    -> {145, 104} (128x128 icon -> center x=209, y=168)
//   Applications -> {387, 104} (128x128 icon -> center x=451, y=168)

let outPath = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "dmg-background.png"
let pixelWidth = 1320
let pixelHeight = 800
let pointWidth: CGFloat = 660
let pointHeight: CGFloat = 400

guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: pixelWidth,
    pixelsHigh: pixelHeight,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
) else {
    FileHandle.standardError.write("Failed to allocate NSBitmapImageRep\n".data(using: .utf8)!)
    exit(1)
}
rep.size = NSSize(width: pointWidth, height: pointHeight)

NSGraphicsContext.saveGraphicsState()
guard let context = NSGraphicsContext(bitmapImageRep: rep) else {
    FileHandle.standardError.write("Failed to create graphics context\n".data(using: .utf8)!)
    exit(1)
}
NSGraphicsContext.current = context
context.cgContext.scaleBy(x: 2.0, y: 2.0)

// Soft light gradient background (high contrast for dark Finder labels in both Light and Dark mode).
let topColor = NSColor(calibratedRed: 0.976, green: 0.980, blue: 0.996, alpha: 1.0).cgColor
let bottomColor = NSColor(calibratedRed: 0.925, green: 0.933, blue: 0.969, alpha: 1.0).cgColor
let space = CGColorSpaceCreateDeviceRGB()
if let gradient = CGGradient(colorsSpace: space, colors: [topColor, bottomColor] as CFArray, locations: [0.0, 1.0]) {
    context.cgContext.drawLinearGradient(
        gradient,
        start: CGPoint(x: 0, y: pointHeight),
        end: CGPoint(x: 0, y: 0),
        options: []
    )
}

// Subtle brand-tinted halo behind the arrow.
let haloRect = CGRect(x: pointWidth / 2 - 95, y: pointHeight / 2 - 95 + 14, width: 190, height: 190)
let haloGradient = CGGradient(
    colorsSpace: space,
    colors: [
        NSColor(calibratedRed: 0.663, green: 0.608, blue: 1.0, alpha: 0.20).cgColor,
        NSColor(calibratedRed: 0.663, green: 0.608, blue: 1.0, alpha: 0.0).cgColor,
    ] as CFArray,
    locations: [0.0, 1.0]
)
if let haloGradient = haloGradient {
    context.cgContext.drawRadialGradient(
        haloGradient,
        startCenter: CGPoint(x: haloRect.midX, y: haloRect.midY), startRadius: 4,
        endCenter: CGPoint(x: haloRect.midX, y: haloRect.midY), endRadius: 95,
        options: []
    )
}

// Installation guide arrow (from right edge of Lumen icon ~278 to left edge of Applications icon ~382).
let accent = NSColor(calibratedRed: 0.545, green: 0.435, blue: 0.945, alpha: 1.0)
accent.setStroke()
accent.setFill()
let arrowY: CGFloat = pointHeight - 168 // AppKit origin is bottom-left.
let arrowPath = NSBezierPath()
arrowPath.move(to: NSPoint(x: 298, y: arrowY))
arrowPath.line(to: NSPoint(x: 362, y: arrowY))
arrowPath.lineWidth = 5
arrowPath.lineCapStyle = .round
arrowPath.lineJoinStyle = .round
arrowPath.stroke()

let headPath = NSBezierPath()
headPath.move(to: NSPoint(x: 349, y: arrowY + 11))
headPath.line(to: NSPoint(x: 363, y: arrowY))
headPath.line(to: NSPoint(x: 349, y: arrowY - 11))
headPath.lineWidth = 5
headPath.lineCapStyle = .round
headPath.lineJoinStyle = .round
headPath.stroke()

// Install hint label below icons.
let hint = "拖动 Lumen 到右侧“应用程序”文件夹即可安装" as NSString
let font = NSFont(name: "PingFangSC-Medium", size: 14) ?? NSFont.systemFont(ofSize: 14, weight: .medium)
let textColor = NSColor(calibratedRed: 0.32, green: 0.34, blue: 0.42, alpha: 1.0)
let attrs: [NSAttributedString.Key: Any] = [
    .font: font,
    .foregroundColor: textColor,
]
let textSize = hint.size(withAttributes: attrs)
let textPoint = NSPoint(x: (pointWidth - textSize.width) / 2, y: pointHeight - 292)
hint.draw(at: textPoint, withAttributes: attrs)

NSGraphicsContext.restoreGraphicsState()

guard let pngData = rep.representation(using: .png, properties: [:]) else {
    FileHandle.standardError.write("Failed to encode PNG\n".data(using: .utf8)!)
    exit(1)
}
try! pngData.write(to: URL(fileURLWithPath: outPath))
print("Created DMG background \(outPath) (\(pixelWidth)x\(pixelHeight)px, 2x)")
