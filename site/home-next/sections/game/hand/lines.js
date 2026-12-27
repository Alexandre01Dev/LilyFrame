// The lines shown beside the sheets: the piece's own HTML, as it stands in the page at this moment, and one rule of hud.css.
const safe = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), c = (k, s) => `<span class="c-${k}">${safe(s)}</span>`

/** An element as HTML text: for each line how long it is, and its colours. What is short stays on one line; of a kind, only the first;
 *  what `shut` matches is not opened. */
export function html(e, shut = 'svg, .marks', depth = 0) {
  const pad = '  '.repeat(depth), tag = e.localName, end = `</${tag}>`, own = [...e.attributes].map((a) => [a.name, a.value.trim()]).filter(([n, v]) => (v || n === 'alt') && n !== 'viewBox')
  const quoted = (v) => (v.includes('"') ? `'${v}'` : `"${v}"`), long = pad.length + tag.length + 2 + own.reduce((n, [a, v]) => n + a.length + v.length + 4, 0)
  const open = pad + c('op', '<') + c('tg', tag) + own.map(([a, v]) => ` ${c('at', a)}${c('op', '=')}${c('st', quoted(v))}`).join('') + c('op', '>'), close = c('op', '</') + c('tg', tag) + c('op', '>')
  if (tag === 'img') return [[long, open]]
  if (e.matches(shut)) return [[long + 1 + end.length, open + c('co', '…') + close]]
  const inside = []; let last = '', more = false
  for (const n of e.childNodes) {
    if (n.nodeType === 3) { const text = n.data.trim(); if (text) inside.push([pad.length + 2 + text.length, pad + '  ' + c('pl', text)]); continue }
    if (n.localName === last) { if (!more) inside.push([pad.length + 3, pad + '  ' + c('co', '…')]); more = true; continue }
    last = n.localName; more = false; inside.push(...html(n, shut, depth + 1))
  }
  const flat = long + inside.reduce((n, l) => n + l[0] - pad.length - 2, 0) + end.length, text = inside.length === 1 && e.children.length === 0
  if (text || !inside.length || (inside.length < 3 && flat <= 46)) return [[flat, open + inside.map((l) => l[1].trimStart()).join(' ') + close]]
  return [[long, open], ...inside, [pad.length + end.length, pad + close]]
}
/** One rule of a style sheet, found by the way it starts, as it is written there. */
export function rule(sheet, start) { const from = sheet.indexOf('\n' + start) + 1; if (!from) return []; return sheet.slice(from, sheet.indexOf('\n}', from) + 2).split('\n') }
/** A line of CSS with its colours. */
export function css(line) {
  const m = /^(\s*)([\w-]+)(:\s*)(.*?)(;?)$/.exec(line); if (!m && /^\s+\S/.test(line)) return values(line); if (!m || /[{}]/.test(line)) return c(/^[.:@\[a-z]/.test(line) ? 'at' : 'pu', line)
  return m[1] + c(m[2].startsWith('--') ? 'to' : 'pr', m[2]) + c('pu', m[3]) + values(m[4]) + c('pu', m[5])
}
const values = (s) => s.replace(/(#[0-9A-Fa-f]{3,8}\b)|(--[\w-]+)|(-?\d*\.?\d+(?:rem|px|em|%|s|deg|rad|fr)?)|([^#\d-]+|[-#])/g, (all, hue, name, n) => (hue ? `<i class="c-chip" style="background:${hue}"></i>${c('nu', hue)}` : name ? c('to', name) : n ? c('nu', n) : c('pl', all)))
