'use strict';
// `webContents.sendInputEvent`: Electron's input events as the ones a FrogLight window gives its page (lilyframe-host's
// view_link.rs `Input`: GLFW's buttons, keys and modifiers).

const BUTTONS = { left: 0, right: 1, middle: 2 };
const MODIFIERS = {
  shift: 1, control: 2, ctrl: 2, alt: 4, meta: 8, command: 8, cmd: 8, capslock: 16, numlock: 32,
};
// (An accelerator's key names, Electron's documentation; a character is its own capital, GLFW's US layout.)
const KEYS = {
  space: 32, plus: 61, escape: 256, esc: 256, enter: 257, return: 257, tab: 258, backspace: 259, insert: 260, delete: 261,
  right: 262, left: 263, down: 264, up: 265, arrowright: 262, arrowleft: 263, arrowdown: 264, arrowup: 265,
  pageup: 266, pagedown: 267, home: 268, end: 269, capslock: 280, scrolllock: 281, numlock: 282, printscreen: 283,
  shift: 340, control: 341, ctrl: 341, alt: 342, meta: 343, command: 343, cmd: 343,
};

function modifiersOf(event) {
  let mods = 0;
  for (const name of Array.isArray(event.modifiers) ? event.modifiers : []) mods |= MODIFIERS[String(name).toLowerCase()] || 0;
  return mods;
}

function keyOf(code) {
  const name = String(code);
  const known = KEYS[name.toLowerCase()];
  if (known) return known;
  const f = /^f([1-9]|1\d|2[0-4])$/i.exec(name);
  if (f) return 289 + Number(f[1]);
  if (name.length === 1 && name > ' ' && name <= '~') return name.toUpperCase().charCodeAt(0);
  return 0;
}

const number = (v) => (Number.isFinite(Number(v)) ? Number(v) : 0);

/** The inputs an event is, in their order; none for one that is not known. */
function inputsOf(event) {
  if (!event || typeof event !== 'object') throw new TypeError('Invalid event object');
  const m = modifiersOf(event);
  const move = { e: 'move', x: number(event.x), y: number(event.y) };
  const button = BUTTONS[event.button] || 0;
  const kind = String(event.type || '').toLowerCase();
  switch (kind) {
    case 'mousemove':
    case 'mouseenter':
      return [move];
    case 'mouseleave':
      return [{ e: 'leave' }];
    case 'mousedown':
      return [move, { e: 'button', b: button, a: 1, m }];
    case 'mouseup':
      return [move, { e: 'button', b: button, a: 0, m }];
    case 'contextmenu':
      return [move, { e: 'button', b: 1, a: 1, m }, { e: 'button', b: 1, a: 0, m }];
    case 'mousewheel':
      // (Pixels, positive up and left, as Electron's; a notch is a hundred of them.)
      return [move, { e: 'scroll', dx: number(event.deltaX) / 100, dy: number(event.deltaY) / 100, m }];
    case 'keydown':
    case 'rawkeydown':
    case 'keyup': {
      const k = keyOf(event.keyCode);
      return k ? [{ e: 'key', k, a: kind === 'keyup' ? 0 : event.isAutoRepeat ? 2 : 1, m }] : [];
    }
    case 'char': {
      const text = String(event.keyCode ?? '');
      const c = /^(enter|return)$/i.test(text) ? 13 : /^space$/i.test(text) ? 32 : [...text].length === 1 ? text.codePointAt(0) : 0;
      // (Return is the key's: a window's page is given no character for it.)
      return c >= 32 ? [{ e: 'char', c }] : [];
    }
    default:
      return [];
  }
}

module.exports = { inputsOf };
