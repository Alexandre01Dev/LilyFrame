// Makes source/letters.fletx: the centre line of each letter of the first page, as points a firefly can hold.
//   swiftc -O tools/letters.swift -o <a temporary folder>/letters && <it> ../polices/FiraSans-Medium.woff2 > source/letters.fletx
import CoreGraphics
import CoreText
import Foundation
let url = URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL
guard let list = CTFontManagerCreateFontDescriptorsFromURL(url) as? [CTFontDescriptor], let first = list.first else { FileHandle.standardError.write("no font\n".data(using: .utf8)!); exit(1) }
let em = 360, side = 640, base = 200, font = CTFontCreateWithFontDescriptor(first, CGFloat(em), nil)
func points(_ g: CGGlyph) -> [(Int, Int)] {
  var a = [UInt8](repeating: 0, count: side * side)
  a.withUnsafeMutableBytes { p in
    let c = CGContext(data: p.baseAddress, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
    c.setFillColor(gray: 1, alpha: 1); var gl = g, at = CGPoint(x: 60, y: base); CTFontDrawGlyphs(font, &gl, &at, 1, c)
  }
  var on = a.map { $0 > 127 }
  func n(_ i: Int) -> [Bool] { [on[i - side], on[i - side + 1], on[i + 1], on[i + side + 1], on[i + side], on[i + side - 1], on[i - 1], on[i - side - 1]] }
  var changed = true                                                   // Zhang and Suen's thinning
  while changed { changed = false
    for pass in 0..<2 { var off: [Int] = []
      for y in 1..<(side - 1) { for x in 1..<(side - 1) { let i = y * side + x; if !on[i] { continue }
        let q = n(i), b = q.filter { $0 }.count; if b < 2 || b > 6 { continue }
        var t = 0; for k in 0..<8 where !q[k] && q[(k + 1) % 8] { t += 1 }; if t != 1 { continue }
        if pass == 0 ? (!(q[0] && q[2] && q[4]) && !(q[2] && q[4] && q[6])) : (!(q[0] && q[2] && q[6]) && !(q[0] && q[4] && q[6])) { off.append(i) } } }
      if !off.isEmpty { changed = true; for i in off { on[i] = false } } } }
  // walk along the line, from an end when there is one
  var out: [(Int, Int)] = [], left = Set(on.indices.filter { on[$0] })
  let ends = left.filter { n($0).filter { $0 }.count == 1 }.sorted()
  var starts = ends + left.sorted()
  while !left.isEmpty { while let s = starts.first, !left.contains(s) { starts.removeFirst() }
    var stack = [starts.removeFirst()]
    while let i = stack.popLast() { if left.remove(i) == nil { continue }; out.append((i % side - 60, side - i / side - base))
      for d in [-side - 1, -side + 1, side - 1, side + 1, -side, -1, 1, side] where left.contains(i + d) { stack.append(i + d) } } }
  return out
}
func spaced(_ p: [(Int, Int)], _ s: Double) -> [[Double]] {
  var k: [[Double]] = []; for (x, y) in p { let a = Double(x) / Double(em), b = Double(y) / Double(em); if !k.contains(where: { hypot($0[0] - a, $0[1] - b) < s }) { k.append([a, b]) } }; return k }
var rows: [String] = []
for ch in Array(Set("BienvenuedansWelcometoLilyFrame")).sorted() {
  var u = Array(String(ch).utf16), g = [CGGlyph](repeating: 0, count: u.count); CTFontGetGlyphsForCharacters(font, &u, &g, u.count)
  var w = CGSize.zero; CTFontGetAdvancesForGlyphs(font, .horizontal, &g, &w, 1); let p = points(g[0])
  let f = { (l: [[Double]]) in "[" + l.map { String(format: "%.3f,%.3f", $0[0], $0[1]) }.joined(separator: ",") + "]" }
  rows.append("    if (c == \"\(ch)\") { return Letter(wide: " + String(format: "%.3f", Double(w.width) / Double(em)) + ", close: " + f(spaced(p, 0.024)) + ", far: " + f(spaced(p, 0.05)) + "); }")
}
print("""
// Made by tools/letters.swift from Fira Sans Medium. Do not change it here.

/// A letter: its width, then points along its centre line, close to each other or not: x, y, x, y… in ems, up from the baseline.
export record Letter { wide: Float, close: List<Float>, far: List<Float> }

export fun letter(c: String): Letter? {
""")
print(rows.joined(separator: "\n"))
print("    return null;\n}")
