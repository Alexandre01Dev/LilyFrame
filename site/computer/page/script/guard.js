// A loop that never ends would stop the whole page, not only the demonstration: when the script has a `while`, a `do` or a `for` with
// conditions, each of its turns first asks whether this has lasted more than half a second. Any other script goes as it was written.
const LOOPS = /\/\/.*|\/\*[^]*?\*\/|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`|\b(while|for)\b\s*\(/g
export const ENDLESS = 'A loop never ended.'

export function guarded(code) {
  const places = []
  for (const m of code.matchAll(LOOPS)) {
    if (!m[1]) continue
    const from = m.index + m[0].length, to = closing(code, from)
    if (to < 0) return code                             // (not finished: it does not run anyway)
    const inside = code.slice(from, to)
    if (m[1] === 'while') places.push([from, `$turn() && (`], [to, ')'])
    else if (/;/.test(inside)) { const first = from + inside.indexOf(';') + 1, second = first + code.slice(first, to).indexOf(';'); places.push([first, code.slice(first, second).trim() ? ' $turn() && (' : ' $turn()'], ...(code.slice(first, second).trim() ? [[second, ')']] : [])) }
  }
  if (!places.length) return code
  const turn = `const $turn = ((turns, from) => () => { if (++turns & 63) return true; const now = performance.now(); if (!from) { from = now; setTimeout(() => { from = 0 }) } if (now - from > 500) throw Error(${JSON.stringify(ENDLESS)}); return true })(0, 0); `
  let out = '', at = 0
  for (const [place, text] of places.sort((a, b) => a[0] - b[0])) { out += code.slice(at, place) + text; at = place }
  return turn + out + code.slice(at)
}
function closing(code, at) {
  for (let depth = 1; at < code.length; at++) if ((depth += { '(': 1, ')': -1 }[code[at]] ?? 0) === 0) return at
  return -1
}
