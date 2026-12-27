// Draws the app icon's layers:  swiftc Tools/icon/draw.swift -o build/draw-icon && build/draw-icon
// With a folder, it makes a whole icon there as an .iconset too, for when actool can’t.
// (Apps/MacMSX/Resources/AppIcon.icon/icon.json puts them together.)
import AppKit

let out = URL(fileURLWithPath: "Apps/MacMSX/Resources/AppIcon.icon/Assets")
let size = 1024.0
var layers: [String: CGImage] = [:]
func layer(_ name: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    layers[name] = c.makeImage()!
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent(name + ".png"))
}
func colour(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(srgbRed: r, green: g, blue: b, alpha: a) }
func box(_ c: CGContext, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double, _ k: CGColor) {
    c.addPath(CGPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerWidth: r, cornerHeight: r, transform: nil))
    c.setFillColor(k); c.fillPath()
}
func gradient(_ c: CGContext, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double, _ top: CGColor, _ bottom: CGColor) {
    c.saveGState()
    c.addPath(CGPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerWidth: r, cornerHeight: r, transform: nil)); c.clip()
    c.drawLinearGradient(CGGradient(colorsSpace: nil, colors: [top, bottom] as CFArray, locations: nil)!, start: CGPoint(x: 0, y: y + h), end: CGPoint(x: 0, y: y), options: [])
    c.restoreGState()
}

let cyan = colour(0.18, 0.74, 0.84), coral = colour(0.98, 0.42, 0.33), gold = colour(1, 0.76, 0.28)

// A cartridge, going into the slot behind: with waves on its label, and a sun.
layer("cartridge") { c in
    gradient(c, 292, 470, 440, 430, 44, colour(0.36, 0.37, 0.4), colour(0.16, 0.165, 0.18))
    for i in 0..<5 { box(c, 330, 860 - Double(i) * 16, 364, 6, 3, colour(0, 0, 0, 0.35)) }
    gradient(c, 332, 548, 360, 226, 24, gold, coral)
    c.saveGState()
    c.addPath(CGPath(roundedRect: CGRect(x: 332, y: 548, width: 360, height: 226), cornerWidth: 24, cornerHeight: 24, transform: nil)); c.clip()
    c.setFillColor(colour(1, 0.95, 0.8)); c.fillEllipse(in: CGRect(x: 452, y: 628, width: 120, height: 120))
    for (y, k) in [(632.0, colour(0.1, 0.48, 0.6)), (604, colour(0.12, 0.6, 0.72)), (576, cyan)] {
        for i in 0..<8 { c.setFillColor(k); c.fillEllipse(in: CGRect(x: 312 + Double(i) * 54 - (y == 604 ? 27 : 0), y: y - 60, width: 62, height: 74)) }
        c.fill(CGRect(x: 332, y: 540, width: 360, height: y - 554))
    }
    c.restoreGState()
}

// The computer: all in one with its keyboard, charcoal, and the keys that move the cursor in a ring of their own.
layer("keys") { c in
    gradient(c, 76, 112, 872, 420, 64, colour(0.33, 0.34, 0.37), colour(0.12, 0.125, 0.14))
    box(c, 262, 482, 500, 22, 11, colour(0.02, 0.02, 0.03))
    for (i, k) in [coral, gold, cyan].enumerated() { box(c, 822 + Double(i) * 30, 486, 16, 14, 5, k) }
    box(c, 112, 146, 800, 312, 26, colour(0.05, 0.055, 0.065))
    func key(_ x: Double, _ y: Double, _ w: Double, _ h: Double = 60, _ k: (Double, Double, Double) = (0.3, 0.31, 0.34)) {
        box(c, x, y - 7, w, h + 4, 12, colour(k.0 * 0.45, k.1 * 0.45, k.2 * 0.45))
        gradient(c, x, y, w, h, 12, colour(min(1, k.0 * 1.25 + 0.05), min(1, k.1 * 1.25 + 0.05), min(1, k.2 * 1.25 + 0.05)), colour(k.0, k.1, k.2))
    }
    let red = (0.95, 0.4, 0.31), blue = (0.16, 0.7, 0.8)
    key(134, 376, 66, 60, red); for i in 0..<6 { key(212 + Double(i) * 74, 376, 62) }
    key(134, 302, 92); for i in 0..<5 { key(238 + Double(i) * 74, 302, 62) }; key(608, 302, 40)
    key(134, 228, 66); for i in 0..<5 { key(212 + Double(i) * 74, 228, 62) }; key(582, 228, 66)
    key(212, 162, 362, 52); key(134, 162, 66, 52); key(586, 162, 62, 52)
    key(742, 350, 82, 76, blue); key(742, 172, 82, 76, blue); key(680, 262, 88, 74, blue); key(798, 262, 88, 74, blue)
}

if CommandLine.arguments.count > 1 {
    let set = URL(fileURLWithPath: CommandLine.arguments[1])
    try! FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
    for (points, scale) in [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
        let n = points * scale
        let c = CGContext(data: nil, width: n, height: n, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        c.interpolationQuality = .high
        c.scaleBy(x: Double(n) / size, y: Double(n) / size)
        // Apple's shape: 824 across, in the middle of 1024.
        let shape = CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerWidth: 186, cornerHeight: 186, transform: nil)
        c.saveGState()
        c.setShadow(offset: CGSize(width: 0, height: -10 * Double(n) / size), blur: 24 * Double(n) / size, color: colour(0, 0, 0, 0.35))
        c.addPath(shape); c.setFillColor(colour(0.1, 0.5, 0.58)); c.fillPath()
        c.restoreGState()
        c.saveGState()
        c.addPath(shape); c.clip()
        gradient(c, 100, 100, 824, 824, 0, colour(0.42, 0.86, 0.9), colour(0.06, 0.4, 0.52))
        c.setShadow(offset: CGSize(width: 0, height: -8 * Double(n) / size), blur: 20 * Double(n) / size, color: colour(0, 0, 0, 0.5))
        for l in ["cartridge", "keys"] { c.draw(layers[l]!, in: CGRect(x: 100, y: 100, width: 824, height: 824)) }
        c.restoreGState()
        try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
            .write(to: set.appendingPathComponent("icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"))
    }
}
