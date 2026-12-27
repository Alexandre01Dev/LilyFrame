// Everything the page Compare may say in figures, with how each one was measured. Nothing is worked out in our favour.
// Memory and graphics: MB of 1,048,576 bytes. Disk: MB of a million bytes. They never share a scale.
// 'soon': the measurement is under way. null: not measured.
const soon = 'soon'
/** The same small chat, macOS: M1 Pro Mac, 16 GB, macOS 27, 27 December 2026, window open, ten seconds at rest, five runs, the middle one. */
export const CHAT = {
  froglet: { memory: 28.6, graphics: 7.5, disk: 26.4, opening: soon, answer: soon, processes: 1 },
  unbound: { memory: 33.6, graphics: 7.4, disk: 76.6, opening: soon, answer: soon, processes: 1 },
  quickjs: { memory: 35.9, graphics: 7.4, disk: 31.8, opening: soon, answer: soon, processes: 1 },
  electron: { memory: 92.6, graphics: 6.9, disk: 300.6, opening: soon, answer: soon, processes: 4 },
  // Tauri and CEF are being weighed again: their figures come back here, and the whole page follows
  tauri: { memory: soon, graphics: soon, disk: soon, opening: soon, answer: soon, processes: soon },
  cef: { memory: soon, graphics: soon, disk: soon, opening: soon, answer: soon, processes: soon },
}
/** A "Hello World!" page, Windows 11: 6 December 2026, ten seconds at rest, windows hidden, one run. */
export const HELLO = { quickjs: { memory: 41.5, disk: 33.7 }, electron: { memory: 157.1, disk: 375.1 } }
/** VS Code. Memory: Mac, night of 29 to 30 November 2026, Unbound with an ordinary Node. A click: Windows, 9 and 10 December 2026, two different tools. */
export const VSCODE = { memory: { unbound: 1566, electron: 976 }, processes: { unbound: 9, electron: 11 }, click: { unbound: 394, electron: 76 } }
/** Opening of the same game screen (a life bar and a bag), both in LilyFrame: Mac, 23 December 2026, in ms. */
export const GAME = { froglet: [46, 52], script: [208, 231] }
export const NAMES = { froglet: 'LilyFrame', unbound: 'LilyFrame Unbound', quickjs: 'LilyFrame', electron: 'Electron', tauri: 'Tauri', cef: 'CEF' }

const HARD = '\u00a0', UNIT = { en: 'MB', fr: 'Mo' }
/** 28.6 → "28.6 MB", "28,6 Mo"; whole numbers keep no decimal when `whole`. */
export const megabytes = (v, lang, whole = false) => v.toLocaleString(lang, { minimumFractionDigits: whole ? 0 : 1, maximumFractionDigits: 1 }) + HARD + UNIT[lang]
/** The size of a row of the page: a weight, or a time for `opening` and `answer`. */
export const amount = (key, v, lang, whole = false) => key === 'opening' || key === 'answer' ? Math.round(v) + HARD + 'ms' : megabytes(v, lang, whole)
export const known = v => typeof v === 'number'
