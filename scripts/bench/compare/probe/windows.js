// Says when a window first shows on the screen, seen from outside (the system's list of windows, which needs no
// permission): one line a window, "milliseconds pid width height". Its last line says how often it looked.
ObjC.import('CoreGraphics'); ObjC.import('Foundation'); ObjC.import('stdlib')
function run(argv) {
  const out = $.NSFileHandle.fileHandleWithStandardOutput, say = s => out.writeData($(s + '\n').dataUsingEncoding(4)), now = () => $.NSDate.date.timeIntervalSince1970 * 1000
  const seen = {}, end = now() + Number(argv[0] || 30) * 1000; let looks = 0, first = true
  const from = now()
  while (now() < end) {
    const all = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0))), t = now(); looks++
    for (const w of all) { const b = w.kCGWindowBounds; if (w.kCGWindowLayer !== 0 || b.Width < 100 || b.Height < 100 || seen[w.kCGWindowNumber]) continue; seen[w.kCGWindowNumber] = 1; if (!first) say(`${t.toFixed(1)} ${w.kCGWindowOwnerPID} ${b.Width} ${b.Height}`) }
    if (first) say('watching'); first = false
    if (looks % 50 === 0) say(`every ${((now() - from) / looks).toFixed(1)}`)
    $.NSThread.sleepForTimeInterval(0.002)
  }
}
