# One site on every screen: LilyFrame pages on phones and tablets

A LilyFrame site is one folder for every platform: Windows, macOS and Linux desktops, Android and iOS phones and
tablets, and the web. A page shows on a phone in one of two ways, chosen by the site, from the same files:

- **(a) Desktop scaled.** The page is laid out as on a desktop, at a width the site names (say 1280 px), and the whole
  picture is zoomed down to fit the screen's width, as a phone's browser shows a page without a viewport meta. Nothing
  in the site changes; text is small but the layout is the desktop's, and the user can pinch to zoom in.
- **(b) Adapted.** The page is laid out at the screen's width (`width=device-width`) and adapts with the usual web
  tools plus a few hooks FrogLight gives every page (below): media queries, `env(safe-area-inset-*)`, and two
  attributes on the root element. The same stylesheet serves the desktop and the phone.

The sample site `native/froglight/android/adapt-site/` shows both: `index.html` is adapted, `desktop.html` is the same
markup and the same `style.css` shown desktop scaled.

## Choosing desktop scaled

The width a page lays out at on a phone or a tablet, first found wins:

1. FrogLight's `--layout-width <px>` (or `--layout-width device`, the screen's width whatever the page asks);
2. the page's `<meta name="viewport" content="width=1280">` (a number; `width=device-width` is the adapted mode);
3. the site's app manifest, `"layout_width": 1280` (LilyFrame's key, not the Web App Manifest's; 200 to 10000), for
   every page of the site that does not say otherwise.

None of them: the page lays out at the screen's width. On a desktop (`data-form-factor="desktop"`) the width is never
forced: a desktop window is as wide as the user makes it. `froglight --device mobile --size 411x914 --layout-width 1280`
shows on Windows what a phone shows.

FrogLight sets the zoom to (window width − side insets) / layout width, between 0.25 and 5, at the first frame and each
time the window's width changes (a rotation): a pinch or a Ctrl + in between is kept until then. The page sees what a
desktop page sees: `innerWidth` is the layout width, `devicePixelRatio` is the screen's scale × the zoom (2.63 × 0.32 =
0.84 for 1280 px on a 411 pt phone), media queries answer the layout width.

Taps, presses and the wheel reach the page's scripts at the page's point (the window's, the pinch and the zoom undone),
as they reach its links and controls. The zoom stays when the page is compiled again (a media query's answer changed);
it is fitted again only when the window's width changes, before the page is laid out for the new size, so that a
rotation's resize event already gives the layout width. A link to another page of the site opens it anew in the same
window (FrogLight runs again, `android.rs` `restart`), in that page's own mode: desktop scaled if it names a width,
adapted otherwise.

## Hooks for adapted pages

| What | Where | On a phone | On a desktop |
|---|---|---|---|
| Viewport | `innerWidth`, `(max-width: …)`, `(orientation: …)` | the screen's width in CSS px (411 on a Pixel-class phone), portrait or landscape | the window's |
| Pixel ratio | `devicePixelRatio`, `(resolution: …)` | the screen's density × the zoom (2.63) | the monitor's scale × the zoom |
| Pointer | `(pointer: coarse)`, `(any-pointer: coarse)`, `(hover: none)`, `(any-hover: none)` | coarse, none | fine, hover |
| Colour scheme | `(prefers-color-scheme: dark)` | the system's dark theme | the system's |
| Less motion | `(prefers-reduced-motion: reduce)` | not read yet: `no-preference` | the user's setting on macOS and Windows |
| System bars | `env(safe-area-inset-top / right / bottom / left)` | the status bar, the navigation bar and the cut-outs, in CSS px, when the page asks for `viewport-fit=cover`; 0 otherwise | 0 |
| Platform | `<html data-platform="…">` | `android`, `ios` | `windows`, `macos`, `linux`; `web` in a browser |
| Form factor | `<html data-form-factor="…">` | `mobile`; `tablet` when the screen's smallest width is 600 dp or more | `desktop` |

- **Attributes.** Set as the page is parsed, before any style or script sees it, unless the page set them itself (an
  author's value wins: a page can say `data-form-factor="desktop"` to keep its desktop rules). CSS selects on them
  (`[data-platform="android"] header { … }`), scripts read `document.documentElement.dataset.platform`, and Froglet
  logic reads them as any attribute of the root.
- **Safe area.** Without `viewport-fit=cover` FrogLight lays the page out between the system's bars (the strip under
  the status bar takes the page's `theme-color`), and the insets are 0. With it the page is laid out under the bars,
  edge to edge, and `env(safe-area-inset-*)` gives the bars' sizes: pad the header and the footer with them. A change
  (a rotation moves the cut-out from the top to a side) compiles the page again.
- **Fixed at compile time.** LilyFrame compiles a page's styles with the media queries answered, so a change of what
  they answer (the width, the orientation, the scheme, the insets) compiles the page again, as a resize does on a
  desktop. Scripts see `matchMedia(…).matches` and its `change` events as in a browser.

## On the C ABI (hosts other than FrogLight)

A host that is not FrogLight (the C# host on Android) tells the device before it opens pages:

```c
lfh_set_device("android", "mobile", /* touch */ 1, /* marks_root */ 1);
lfh_set_safe_area(top, right, bottom, left);   /* CSS px, when the page asks for viewport-fit=cover */
lfh_set_color_scheme(scheme);
```

The device is the process's: pages compiled afterwards see it. NULL for a name keeps the current one; an unknown name is
LFH_INVALID_ARGUMENT, nothing changed. `marks_root` is 0 by default (test suites and benches comparing pages with a
browser see the page's own attributes only); an app's host turns it on. Desktop scaled is the host's to do: it lays the
page out at the layout width, `lfh_view_frame(view, host, 0, 0, 1280, 1280 * height / width, screen pixels / 1280)`,
and gives pointer positions in the same units. The C ABI does not hand the page's viewport meta back yet: a host reads
the width from its manifest or its own settings (FrogLight's frame loop, `desktop_width` in `froglight/src/main.rs`, is
the reference).

## Not yet

- `--layout-width`, `--device` and `--platform` are FrogLight's command line; on Android FrogLight has no command line,
  so a site chooses with its viewport meta or its manifest.
- A page's `<meta name="viewport">` `initial-scale`, `minimum-scale`, `maximum-scale` and `user-scalable` are not read;
  the pinch zoom is FrogLight's (0.25 to 5).
- `(any-pointer: fine)` on a tablet with a mouse or a stylus plugged in answers as the primary pointer.
- A rotation of a desktop-scaled page fires two resize events: the new height first, then the new `devicePixelRatio`
  once the frame drawn at the new zoom has set it (a browser fires one).
- iOS: the hooks are the same code, untested (the iOS shell is a draft, never compiled).
