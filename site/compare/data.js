// Everything the page Compare may say in figures, with how each one was measured. Nothing is worked out in our favour.
// Memory and graphics: MB of 1,048,576 bytes. Disk: MB of a million bytes. They never share a scale.
// 'soon': the measurement is under way. null: not measured.
const soon = 'soon'
/** The same small chat, macOS: M1 Pro Mac, 16 GB, macOS 27, 27 December 2026, a page of 480 x 360, window open, ten seconds at rest, five runs, the middle one,
 *  all in the same series. Tauri with the three processes of WebKit that macOS starts for it (29.3 without them). CEF is CEF 127, of 2024, the one OBS ships. */
export const CHAT = {
  froglet: { memory: 28.8, graphics: 7.5, disk: 26.4, opening: soon, answer: soon, processes: 1 },
  unbound: { memory: 33.3, graphics: 7.5, disk: 76.6, opening: soon, answer: soon, processes: 1 },
  quickjs: { memory: 35.8, graphics: 7.5, disk: 31.8, opening: soon, answer: soon, processes: 1 },
  electron: { memory: 94.1, graphics: 6.9, disk: 300.7, opening: soon, answer: soon, processes: 4 },
  tauri: { memory: 66.3, graphics: 8.2, disk: 3.2, opening: soon, answer: soon, processes: 4 },
  cef: { memory: 150.9, graphics: 7.5, disk: 271.9, opening: soon, answer: soon, processes: 6 },
}
/** A "Hello World!" page, Windows 11: 6 December 2026, ten seconds at rest, windows hidden, one run. */
export const HELLO = { quickjs: { memory: 41.5, disk: 33.7 }, electron: { memory: 157.1, disk: 375.1 } }
/** VS Code. Memory: Mac, night of 29 to 30 November 2026, Unbound with an ordinary Node. A click: Windows, 9 and 10 December 2026, two different tools. */
export const VSCODE = { memory: { unbound: 1566, electron: 976 }, processes: { unbound: 9, electron: 11 }, click: { unbound: 394, electron: 76 } }
/** Opening of the same game screen (a life bar and a bag), both in LilyFrame: Mac, 23 December 2026, in ms. */
export const GAME = { froglet: [46, 52], script: [208, 231] }
export const NAMES = { froglet: 'LilyFrame', unbound: 'LilyFrame Unbound', quickjs: 'LilyFrame', electron: 'Electron', tauri: 'Tauri', cef: 'CEF 127' }

const HARD = '\u00a0', UNIT = { en: 'MB', fr: 'Mo' }
/** 28.6 → "28.6 MB", "28,6 Mo"; whole numbers keep no decimal when `whole`. */
export const megabytes = (v, lang, whole = false) => v.toLocaleString(lang, { minimumFractionDigits: whole ? 0 : 1, maximumFractionDigits: 1 }) + HARD + UNIT[lang]
/** The size of a row of the page: a weight, or a time for `opening` and `answer`. */
export const amount = (key, v, lang, whole = false) => key === 'opening' || key === 'answer' ? Math.round(v) + HARD + 'ms' : megabytes(v, lang, whole)
/** By how much the lighter one takes less. A gap in our favour is told down to the whole megabyte below, one in theirs as it is. */
export const gap = (key, ours, theirs, lang) => ours < theirs ? amount(key, Math.floor(theirs - ours + 1e-6), lang, true) : amount(key, ours - theirs, lang, true)
export const known = v => typeof v === 'number'
