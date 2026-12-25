// The colours of a script, line by line, on the class names of home/code.css: comments, texts and templates with what stands in their
// ${ }, numbers, words of the language, functions, properties.
const WORDS = new Set('async await break case catch class const continue default delete do else export extends finally for from function get if import in instanceof let new null of return set static super switch this throw true false try typeof undefined var void while yield'.split(' '))
const PIECES = /(\/\/.*|\/\*[^]*?(?:\*\/|$))|("(?:\\.|[^"\\\n])*"?|'(?:\\.|[^'\\\n])*'?)|(`)|(\b\d[\d_.]*(?:e[+-]?\d+)?n?\b|\b0x[\da-f]+\b)|([A-Za-z_$][\w$]*)|([{}()[\];,.:])|([^\sA-Za-z_$\d"'`{}()[\];,.:]+)/gi
const safe = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;')

/** What a script is made of: [class, text] pairs, in order; a plain text has no class. */
function pieces(text) {
  const found = []; let at = 0, m
  PIECES.lastIndex = 0
  while ((m = PIECES.exec(text))) {
    if (m.index > at) found.push(['', text.slice(at, m.index)])
    at = PIECES.lastIndex
    if (m[3]) { at = template(text, m.index, found); PIECES.lastIndex = at; continue }
    const after = text.slice(at), kind = m[1] ? 'co' : m[2] ? 'st' : m[4] ? 'nu' : m[6] ? 'pu' : m[7] ? 'op'
      : WORDS.has(m[5]) && text[m.index - 1] !== '.' ? 'kw' : /^\s*\(/.test(after) ? 'fn' : text[m.index - 1] === '.' ? 'pr' : ''
    found.push([kind, m[0]])
  }
  if (at < text.length) found.push(['', text.slice(at)])
  return found
}

/** A template from its first quote: its text, and what stands in each ${ }, coloured as a script. Answers where it ends. */
function template(text, from, found) {
  let at = from + 1, start = from
  for (; at < text.length && text[at] !== '`'; at++) {
    if (text[at] === '\\') { at++; continue }
    if (text[at] !== '$' || text[at + 1] !== '{') continue
    let depth = 1, end = at + 2
    while (end < text.length && depth) depth += { '{': 1, '}': -1 }[text[end++]] ?? 0
    found.push(['st', text.slice(start, at)], ['pu', '${'], ...pieces(text.slice(at + 2, depth ? end : end - 1)), ...(depth ? [] : [['pu', '}']]))
    start = end; at = end - 1
  }
  const end = Math.min(at + 1, text.length)
  found.push(['st', text.slice(start, end)])
  return end
}

/** The HTML of each line of a script. */
export function colour(text) {
  const lines = ['']
  for (const [kind, piece] of pieces(text)) {
    piece.split('\n').forEach((part, i) => {
      if (i) lines.push('')
      if (part) lines[lines.length - 1] += kind ? `<span class="c-${kind}">${safe(part)}</span>` : safe(part)
    })
  }
  return lines
}
