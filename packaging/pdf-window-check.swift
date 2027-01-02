// Inspect the actual native window, not simply the correctness of its PDF file.
// The synthetic page contains dark text on white, well below the app chrome.
import Foundation
import CoreGraphics
import ImageIO
guard (2...3).contains(CommandLine.arguments.count),
      let imageSource = CGImageSourceCreateWithURL(URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL, nil),
      let image = CGImageSourceCreateImageAtIndex(imageSource, 0, nil)
else { fatalError("Missing PDF window screenshot") }
let w = image.width, h = image.height
guard w >= 300, h >= 300, w <= 10000, h <= 10000 else {
    fatalError("Unexpected screenshot dimensions")
}
var bytes = [UInt8](repeating: 0, count: w * h * 4)
let decoded = bytes.withUnsafeMutableBytes { buffer -> Bool in
    guard let context = CGContext(data: buffer.baseAddress, width: w, height: h,
                                  bitsPerComponent: 8, bytesPerRow: w * 4,
                                  space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue |
                                     CGBitmapInfo.byteOrder32Big.rawValue)
    else { return false }
    context.draw(image, in: CGRect(x: 0, y: 0, width: CGFloat(w), height: CGFloat(h)))
    return true
}
guard decoded else { fatalError("Could not decode screenshot") }
// Stay in the central part of the actual window; excludes toolbar, shadow and footer.
var white = 0, dark = 0, total = 0
var red = 0, green = 0, blue = 0
for y in (h * 28 / 100)..<(h * 72 / 100) {
    for x in (w * 20 / 100)..<(w * 80 / 100) {
        let i = (y * w + x) * 4
        let r = Int(bytes[i]), g = Int(bytes[i + 1]), b = Int(bytes[i + 2])
        if min(r, min(g, b)) > 250 { white += 1 }
        if max(r, max(g, b)) < 110 { dark += 1 }
        if r > 130 && r > g + 50 && r > b + 50 { red += 1 }
        if g > 130 && g > r + 50 && g > b + 50 { green += 1 }
        if b > 130 && b > r + 50 && b > g + 50 { blue += 1 }
        total += 1
    }
}
guard white > total / 10, dark > total / 2000 else {
    fatalError("PDF view appears blank: white=\(white), dark=\(dark), total=\(total)")
}
print("Native PDF window: visible page and dark text (white=\(white), dark=\(dark))")

if CommandLine.arguments.count == 3 && CommandLine.arguments[2] == "dense" {
    guard red > 1000, green > 1000, blue > 1000 else {
        fatalError("Dense PDF missing color regions: red=\(red), green=\(green), blue=\(blue)")
    }
    print("Native dense PDF colors: red=\(red), green=\(green), blue=\(blue)")
}
