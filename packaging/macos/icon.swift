// SPDX-License-Identifier: MIT
// Renders an SVG into a square PNG with macOS's icon margin (10% a side), keeping transparency.
//   swift icon.swift INPUT.svg OUTPUT.png EDGE
import AppKit

let args = CommandLine.arguments
guard args.count == 4, let edge = Int(args[3]), edge > 0 else {
    FileHandle.standardError.write("usage: icon.swift INPUT.svg OUTPUT.png EDGE\n".data(using: .utf8)!)
    exit(2)
}
guard let image = NSImage(contentsOf: URL(fileURLWithPath: args[1])) else {
    FileHandle.standardError.write("icon.swift: cannot read \(args[1])\n".data(using: .utf8)!)
    exit(1)
}
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: edge, pixelsHigh: edge, bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0)!
let inset = Double(edge) * 0.1
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
image.draw(in: NSRect(x: inset, y: inset, width: Double(edge) - 2 * inset, height: Double(edge) - 2 * inset))
NSGraphicsContext.restoreGraphicsState()
try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[2]))
