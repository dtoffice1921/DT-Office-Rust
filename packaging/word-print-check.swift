// Independent macOS PDFKit check of the generated vector PDF.
import Foundation
import PDFKit
import CoreGraphics
guard CommandLine.arguments.count == 2,
      let doc = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1])),
      doc.pageCount >= 3 else { fatalError("Invalid PDF or page count") }
func norm(_ s: String) -> String {
    return s.precomposedStringWithCanonicalMapping
        .split(whereSeparator: { $0.isWhitespace })
        .joined(separator: "")
}
var text = ""
var landscape = false
for i in 0..<doc.pageCount {
    guard let page = doc.page(at: i), let content = page.string else { fatalError("Page lacks selectable text") }
    let box = page.bounds(for: .mediaBox)
    if abs(box.width - 595.3) < 1 && abs(box.height - 419.5) < 1 { landscape = true }
    else if !(abs(box.width - 419.5) < 1 && abs(box.height - 595.3) < 1) { fatalError("Unexpected page geometry: \(box)") }
    text += content
}
let n = norm(text)
for s in ["VẬT LÍ NHIỆT", "ĐẦU TRANG ĐẦU A", "ĐẦU TRANG THƯỜNG A", "DÒNG AN TOÀN ĐÃ SỬA", "ĐẦU TRANG B", "TRANG B 7", "PHẦN B"] {
    if !n.contains(norm(s)) { fatalError("Missing text: \(s)") }
}
guard landscape else { fatalError("No landscape section") }
print("PDFKit: \(doc.pageCount) pages, portrait and landscape, selectable Vietnamese text and PAGE 7")
