'use strict';
// A BrowserWindow's title bar: what its options ask (titleBarStyle, frame, trafficLightPosition, titleBarOverlay) and
// what setWindowButtonVisibility, setWindowButtonPosition and setTitleBarOverlay change, as FrogLight's window is told it
// (its INIT's `titleBar`, then a `titleBar` command at each change):
//
//   null        the window keeps the system's title bar (Electron's default);
//   otherwise   the window has none, and the page draws its own (VS Code's custom title bar) under the window's buttons:
//     buttons     whether the window shows its buttons: macOS, the system's own, in the page's top left; elsewhere, the
//                 overlay's (Windows: the ones the host draws in the page's top right);
//     bar         macOS: the height in points of the bar the buttons are vertically centred in, as Electron places them
//                 (its WindowButtonsProxy): the taller of the overlay's height and twice the buttons' top margin
//                 (trafficLightPosition, setWindowButtonPosition) plus their height, else the system's title bar;
//     position    macOS: the buttons' margin the app asked for ({x, y}), or null. Only its y is honoured: the engine puts
//                 the leading button 7 points in, as the system does (window_install_system_buttons takes no x);
//     overlay     the Window Controls Overlay the page sees (titleBarOverlay: navigator.windowControlsOverlay and
//                 env(titlebar-area-*)), with its CSS colour, its symbols' and its height, or null.
//
// Electron's rules: a window keeps the system's title bar unless its titleBarStyle is another than 'default' or frame is
// false. On macOS, a window whose title bar is hidden (any style but the default) keeps its buttons, and a frameless one
// (frame: false alone) has none; elsewhere a window has buttons only with an overlay, and 'hiddenInset' and
// 'customButtonsOnMac' are macOS's ('hidden' elsewhere). An overlay is only for a window without the system's title bar.

const os = require('node:os');

const STYLES = new Set(['hidden', 'hiddenInset', 'customButtonsOnMac']);

function point(p) {
  return p && typeof p === 'object' && Number.isFinite(p.x) && Number.isFinite(p.y) ? { x: p.x, y: p.y } : null;
}

/** An overlay's options (titleBarOverlay: true, or {color, symbolColor, height}), each one left out kept from `base`. */
function overlayOf(value, base = null) {
  if (!value) return null;
  const o = base ? { ...base } : { color: null, symbolColor: null, height: null };
  if (value === true) return o;
  if (typeof value !== 'object') return null;
  const color = (v) => (typeof v === 'string' && v.trim() ? v.trim() : undefined);
  if (color(value.color) !== undefined) o.color = color(value.color);
  if (color(value.symbolColor) !== undefined) o.symbolColor = color(value.symbolColor);
  if (Number.isFinite(value.height) && value.height > 0) o.height = Math.round(value.height);
  return o;
}

/** The title bar a window's constructor options ask for (the state the setters then change). */
function titleBarState(options = {}) {
  const style = STYLES.has(options.titleBarStyle) ? options.titleBarStyle : 'default';
  const custom = style !== 'default' || options.frame === false;
  return {
    custom,
    style,
    buttons: style !== 'default',
    position: point(options.trafficLightPosition),
    overlay: custom ? overlayOf(options.titleBarOverlay) : null,
  };
}

/** macOS 26 (Darwin 25) and later: the window's buttons 14 points tall in a title bar of 32; before, 16 in 28. */
function macMetrics(release = os.release()) {
  const tahoe = Number(String(release).split('.')[0]) >= 25;
  return tahoe ? { button: 14, titleBar: 32 } : { button: 16, titleBar: 28 };
}

/** What FrogLight's window is told of a title bar `state` (see the top of this file). */
function describe(state, platform = process.platform, release = os.release()) {
  if (!state || !state.custom) return null;
  const overlay = state.overlay ? { ...state.overlay } : null;
  if (platform !== 'darwin') return { buttons: !!overlay, bar: null, position: null, overlay };
  const { button, titleBar } = macMetrics(release);
  // (hiddenInset: the margin Electron gives its buttons there, as titleBarStyle's look before Electron 13.)
  const position = state.position || (state.style === 'hiddenInset' ? { x: 12, y: 11 } : null);
  const bar = Math.max((overlay && overlay.height) || 0, position ? 2 * Math.max(0, position.y) + button : 0) || titleBar;
  return { buttons: !!state.buttons, bar, position: state.position ? { ...state.position } : null, overlay };
}

module.exports = { titleBarState, overlayOf, describe, macMetrics, point };
