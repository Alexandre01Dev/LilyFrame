// Lines of real source, taken from the app's own files and coloured as on the home page: names in pink, values in cream, a colour with its swatch.
const safe = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c])
const FLETX = /(?<note>\/\/.*)|(?<value>"[^"]*"|#[0-9A-F]{6}\b|\b\d+(?:\.\d+)?\b)|(?<name><\/\w+|(?<!\w)<[A-Za-z]\w*|@\w+|\b(?:client|server|role|include|import|as|store(?![(}])|const|fun|export|return|state|derived|effect|if|else|for|in|key|async|await|shader|pixel|true|false)\b)/g
const MOSS = /(?<note>\/\/.*)|(?<value>#[0-9A-Fa-f]{6,8}\b|(?<=: )[^;{}]+)|(?<name>^\s*(?:tokens(?: @\w+)?|page|style \w+)|variant \w+|:\w+(?= \{))/g
/** One line, with its indent kept when it goes on under itself. */
export const line = (source, moss) => {
  const indent = source.match(/^ */)[0].length, words = source.slice(indent); let html = '', last = 0
  for (const m of words.matchAll(moss ? MOSS : FLETX)) { const { note, value, name } = m.groups; html += safe(words.slice(last, m.index)) + (note ? `<em>${safe(note)}</em>` : name ? `<i>${safe(name)}</i>` : `<b>${safe(value).replace(/#[0-9A-F]{6}\b/gi, c => `<s style="background:${c}"></s>${c}`)}</b>`); last = m.index + m[0].length }
  return `<span class="line" style="--in:${indent}"><span>${html + safe(words.slice(last)) || ' '}</span></span>`
}
/** Pieces of a file: `from` and `to` find the first and the last line of each; what is not shown is not hidden either, a gap says so. */
export function paint(file, source, pieces) {
  const all = source.trimEnd().split('\n'), moss = file.endsWith('.moss'), gap = '<span class="line" style="--in:0"><span><em>...</em></span></span>'; let end = -1
  const take = ([from, to, cut]) => { const a = all.findIndex(l => from.test(l)); if (a < 0) throw Error(`${file}: ${from} is not there`); let b = a; if (to) while (b < all.length - 1 && !(b > a && to.test(all[b]))) b++; const lines = all.slice(a, b + 1), less = Math.min(...lines.filter(l => l.trim()).map(l => l.match(/^ */)[0].length)); const far = !moss && end >= 0 && a > end + 1; end = b; return `<span class="piece">${far ? gap : ''}${lines.map(l => line(l.slice(less), moss)).join('')}${cut ? gap : ''}</span>` }
  return `<figure class="file"><figcaption>${file}</figcaption><pre><code>${pieces.map(take).join('')}</code></pre></figure>`
}
