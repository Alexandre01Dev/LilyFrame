// `osascript -l JavaScript on-screen.js <pid>`: says on stderr, with the time, whether the window server shows a window of
// that process, first and each time it changes, for ten seconds.
ObjC.import('CoreGraphics');
function run([pid]) {
  let was = null;
  for (const end = Date.now() + 10000; Date.now() < end; delay(0.005)) {
    const windows = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly, 0)));
    const shown = windows.some((w) => w.kCGWindowOwnerPID === Number(pid));
    if (shown !== was) console.log(JSON.stringify({ shown, at: Date.now() }));
    was = shown;
  }
}
