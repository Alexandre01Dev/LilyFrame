# What an application's maker must read before updating

What may change how an application behaves, and what is not there yet. One line for what changed, one for what to do. Improvements
that ask nothing of anybody are in the commits. Newest first.

## Next release

### An Electron application (unbound-electron)

- **A page's Content-Security-Policy is applied.** It was read and never held. What it refuses is no longer asked for, over the
  main process or the bridge's own network (another site's `fetch`, `XMLHttpRequest`, `WebSocket`), at each redirect; the
  console says so in Chromium's words.
  **So are the scripts written in the page itself:** an inline `<script>`, an `onclick="…"`, a `javascript:` link no longer run under a
  list without `'unsafe-inline'`, their nonce or their hash. A page whose own policy forbids its own inline scripts stops working
  there, as it does in Chromium. What the application itself runs (`executeJavaScript`, a preload) is not held to it.
  *Do:* open your pages once and read the console. `UNBOUND_ELECTRON_TRACE_POLICY=1` says what the main process would refuse and
  refuses nothing, there or in the bridge.
- **Only your own pages read your own scheme whole.** The scripts of any page of the web you showed read all a `protocol.handle`
  answered. Whatever is not a page of an application's scheme or of a file, a sandboxed iframe without `allow-same-origin` and a
  `data:` page included, now needs `supportFetchAPI` and `corsEnabled` among the scheme's privileges, and an
  `Access-Control-Allow-Origin` in the answer (`*`, or `null` for a page of no origin).
  *Do:* if a web page of yours, or a sandboxed frame, fetches your scheme, answer with that header. `webSecurity: false` lifts it,
  with all of CORS.
- **An iframe's page speaks in its own name.** A page two iframes in was asked for as if by the window's page: with its
  `SameSite` cookies, and shown in spite of `X-Frame-Options` or `frame-ancestors`.
  *Do:* nothing, unless a page of yours was shown only because of it: it says itself who may frame it.
- **Cookies are bounded and their prefixes hold.** 180 a site, 4,096 bytes each; `__Host-` and `__Secure-` cookies that break
  their rules are refused, and http no longer replaces a `Secure` one.
- **An answer the main process gathers whole is 384 MB at most**, unpacked. Longer, its request fails. A streamed one has no bound.
- **`app.requestSingleInstanceLock()` is a lock.** It always answered `true`, and two copies of an application wrote over each other's
  profile: what one had saved, the other lost. One copy alone has it now on a profile (`userData`, as it is at the first call),
  the others are told `false` and what they were started with comes to the first as `second-instance`.
  *Do:* call it, and quit when it says `false`, if two copies of yours are not meant to share a profile. An application that never
  calls it is as before: nothing keeps a second copy from its profile.
- **`app.relaunch()` starts the application again, once this one has ended.** It started a bare Node on its folder, at once.
- **What servers let it keep is kept.** A session that keeps its data has an HTTP cache without asking, as Electron's: in its folder of the
  application's user data (`http-cache`), 200 MB at most, 64 when the disk is nearly full. Nothing is kept of a session in memory. A file whose
  server says nothing of how long it is good for may come from there, as in Chromium.
  *Do:* nothing, unless a page of yours counted on each request reaching its server: answer `Cache-Control: no-store`, or call
  `session.setHttpCache(null)`, or start with `--disable-http-cache`.
- **Not there yet, and silent:** `session.setCertificateVerifyProc` and `session.setProxy` are accepted and do nothing.
  *Do:* do not count on them.

### An application on FrogLight

- **Nothing runs in an iframe whose `sandbox` gives no scripts, whoever fills it.** With `allow-same-origin` its page may put markup in
  it (`contentDocument.body.innerHTML`), as a mail reader does with a letter: the letter's `on…` attributes ran, with all the page may
  do. They run no more, nor once they are moved out of it. The page's own listeners there are heard as before.
  *Do:* nothing, unless a page of yours counted on them: give the iframe `allow-scripts`, or listen from the page.
- **What a page puts in such an iframe is drawn.** An empty one filled that way stayed white.
- **Native page logic asks for a grant.** A page's Froglet library runs only in a window started with `--grant froglet-native`,
  or in a macOS application whose Info.plist grants it (`FrogLightGrant`); a grant inside an XML comment is none.
  *Do:* say it in your package. A page without it stays as its markup is, with nothing moving.
- **An iframe apart from your site does not run its native logic**: `sandbox` without `allow-same-origin`, or a `data:` address.
- **A borderless window** (`display_override: borderless`) is for an application the user started. An archive opened from a file
  has the next mode it asks for.
- **`LFJS_CODE_CACHE` leaves a folder of yours alone.** Given one that holds anything but a cache's files, it uses none and says so.
  Before, it emptied it.

### A page's style

- **`@counter-style`:** a text longer than 120 characters is left to the style's fallback, as in Chromium.
- **`stroke-dasharray`:** 100,000 dashes at most for a whole shape.
- **A picture has 2,000,000 shapes at most**, 128 MB of them. A page that asks for more is drawn without those past them, and its
  console says so once.
- **A gradient goes no further than 16,384 pixels a side, and is stretched past them**, but one that goes down a tall box, drawn
  row for row whatever its height. Behind a page taller than 8,192 px on a screen of two pixels a point, its stripes and edges
  were blurred and its first row took the last one's colour: they are exact now.
