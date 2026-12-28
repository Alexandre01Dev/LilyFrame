// The figures of the page Compare, with how each one was measured. Nothing here is estimated.
// Memory: MB of 1,048,576 bytes. Disk: MB of a million bytes. They never share a scale.
/** The same small chat, macOS: M1 Pro Mac, 16 GB, macOS 27, 27 December 2026, a page of 480 x 360, window open, ten seconds at rest, five runs, the middle one,
 *  all in the same series. Tauri 2.12 with the three processes of WebKit that macOS starts for it. CEF is CEF 127, of 2024, the one OBS ships. */
export const CHAT = {
  froglet: { memory: 28.8, disk: 26.4, processes: 1 }, unbound: { memory: 33.3, disk: 76.6, processes: 1 },
  electron: { memory: 94.1, disk: 300.7, processes: 4 }, tauri: { memory: 66.3, disk: 3.2, processes: 4 }, cef: { memory: 150.9, disk: 271.9, processes: 6 },
}
/** What LilyFrame wins, against the opponent that was chosen. Tauri is smaller on disk, and everyone knows it: its figure is shown, with our answer as large beside it. */
export const wins = (key, ours, rival) => CHAT[ours][key] < CHAT[rival][key]
/** The same small counter as a web page: every file served, gzip level 9, headers left out. 27 December 2026, Vue and React the day before. In bytes. */
export const WEB = { lily: 12700, vue: 23009, svelte: 23765, react: 69419 }
export const NAMES = { froglet: 'LilyFrame', unbound: 'LilyFrame Unbound', quickjs: 'LilyFrame', electron: 'Electron', tauri: 'Tauri', cef: 'CEF 127' }

const HARD = '\u00a0', UNIT = { en: 'MB', fr: 'Mo' }
/** 28.6 → "28.6 MB", "28,6 Mo"; whole numbers keep no decimal when `whole`. */
export const megabytes = (v, lang, whole = false) => v.toLocaleString(lang, { minimumFractionDigits: whole ? 0 : 1, maximumFractionDigits: 1 }) + HARD + UNIT[lang]
/** What a rope says: a weight, or a number of processes. */
export const amount = (key, v, lang, whole = false) => key === 'processes' ? String(v) : megabytes(v, lang, whole)
/** By how much LilyFrame takes less, down to the whole megabyte below. */
export const gap = (key, ours, theirs, lang) => amount(key, Math.floor(theirs - ours + 1e-6), lang, true)
export const known = v => typeof v === 'number'
