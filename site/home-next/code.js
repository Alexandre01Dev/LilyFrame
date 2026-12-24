// The colours of code: MOSS as Ribbit's own grammar cuts it (Editors/Languages/moss), Froglet and its screens (.fletx), and the few
// other languages the page shows. paint(text, language) gives HTML; the colours are in code.css, on class names of two letters.
const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
const span = (c, s) => `<span class="c-${c}">${safe(s)}</span>`
const words = s => new Set(s.split(' '))

// ---- MOSS: comments, texts, the names of blocks and styles, @conditions, :states, properties, colours, numbers, theme.names
const MOSS = /(\/\/.*|\/\*[\s\S]*?\*\/)|("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')|(^[ \t]*)(tokens|breakpoints|page|style|sheet|keyframes)\b(?:([ \t]+)([\w.-]+))?|(@[\w-]+)|(:[a-z][\w-]*(?=\s*\{))|(\bvariant\b)([ \t]+)([\w-]+)|([A-Za-z_][\w.-]*)(?=\s*:)|(#[0-9A-Fa-f]{3,8}\b)|((?<![\w.-])(?:\d+(?:\.\d+)?|\.\d+)(?:px|rem|em|vw|vh|ch|fr|ms|s|deg|rad|turn|%)?(?![\w-]))|([{};:,()])|([A-Za-z_][\w.-]*)/gm
export function moss(text, tokens = []) {
  const known = new Set(tokens.length ? tokens : [...(text.match(/tokens[^{]*\{([^}]*)\}/)?.[1] ?? '').matchAll(/([\w-]+)\s*:/g)].map(m => m[1])); let out = '', at = 0, m; MOSS.lastIndex = 0
  while ((m = MOSS.exec(text))) {
    out += safe(text.slice(at, m.index)); at = MOSS.lastIndex
    if (m[1]) out += span('co', m[1]); else if (m[2]) out += span('st', m[2])
    else if (m[4]) out += m[3] + span('kw', m[4]) + (m[6] ? m[5] + span(m[4] === 'tokens' ? 'pl' : 'ty', m[6]) : '')
    else if (m[7]) out += span('kw', m[7]); else if (m[8]) out += span('at', m[8]); else if (m[9]) out += span('kw', m[9]) + m[10] + span('ty', m[11])
    else if (m[12]) out += span('pr', m[12]); else if (m[13]) out += `<span class="c-nu"><i class="c-chip" style="background:${m[13]}"></i>${m[13]}</span>`; else if (m[14]) out += span('nu', m[14]); else if (m[15]) out += span('pu', m[15])
    else out += known.has(m[16]) ? span('to', m[16]) : safe(m[16])
    if (MOSS.lastIndex === m.index) MOSS.lastIndex++
  }
  return out + safe(text.slice(at))
}

// ---- languages of words: Froglet first, with its tags
const LANG = {
  froglet: [words('state derived effect store fun var const return for in if else while match using import export include class struct record enum throw try catch finally ref null true false is as await async move let key include'), words('Int Float String Bool List Map Set Node Event Void Error')],
  js: [words('import from export const let var function return if else for of in new class async await true false null'), words('')],
  rust: [words('pub fn let mut for in struct use impl return if else match self as unsafe extern crate mod true false'), words('Vec String usize i32 u32 u64 f64 str Result Self Ok')],
  python: [words('def return import from for in if else elif try except raise class as with None True False not and or'), words('str int float list dict')],
  c: [words('return struct typedef const if else for while static include void extern true false auto using namespace new'), words('int char float double uint32_t size_t bool')],
  java: [words('public static class record return new if else for final private import package void this true false null'), words('String int double boolean List')],
  cs: [words('public static record class return new var using void if else for foreach true false null string int'), words('String List')],
}
export function code(text, language = 'froglet') {
  const [kw, ty] = LANG[language] ?? LANG.js, comment = language === 'python' ? '#.*' : '\\/\\*[\\s\\S]*?\\*\\/|\\/\\/.*'
  const re = new RegExp(`(${comment})|("(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*')|(<\\/?[A-Za-z][\\w.-]*|\\/>)|(\\b\\d+(?:\\.\\d+)?\\b%?)|([A-Za-z_@#]\\w*)|([{}()\\[\\];,.:])|([^\\sA-Za-z_\\d"'])`, 'g'); let out = '', at = 0, m
  while ((m = re.exec(text))) {
    out += safe(text.slice(at, m.index)); at = re.lastIndex; const s = m[0]
    if (m[1]) out += span('co', s); else if (m[2]) out += span('st', s)
    else if (m[3]) out += language === 'froglet' && !/[\w>)]$/.test(text.slice(0, m.index)) ? span('tg', s) : s.length > 1 && s[0] === '<' ? span('op', '<') + code(s.slice(1), language) : span('op', s)
    else if (m[4]) out += span('nu', s)
    else if (m[5]) out += kw.has(s) ? span('kw', s) : ty.has(s) ? span('ty', s) : /^\s*\(/.test(text.slice(at)) ? span('fn', s) : /^=(?!=)/.test(text.slice(at)) && /<[A-Za-z][^<>]*$/.test(text.slice(0, m.index)) ? span('at', s) : text[m.index - 1] === '.' ? span('pr', s) : safe(s)
    else out += span(m[6] ? 'pu' : 'op', s)
  }
  return out + safe(text.slice(at))
}
export const paint = (text, language) => language === 'moss' ? moss(text) : code(text, language)
