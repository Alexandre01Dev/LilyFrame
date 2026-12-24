// The colours of code in the documentation: paint(text, type) gives HTML. The classes are in docs.css, the roles are those of the home page's code.
const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')

// A language is one regular expression whose named groups are the colours; what no group takes stays as it is.
const by = rule => text => {
  let out = '', at = 0
  for (const m of text.matchAll(rule)) {
    const [colour, word] = Object.entries(m.groups).find(g => g[1] !== undefined)
    out += safe(text.slice(at, m.index)) + `<span class="c-${colour}">${safe(word)}</span>`; at = m.index + word.length
  }
  return out + safe(text.slice(at))
}
const js = by(/(?<co>\/\/.*|\/\*[\s\S]*?\*\/)|(?<st>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)|(?<kw>\b(?:const|let|var|function|return|if|else|for|of|in|new|import|from|export|async|await|try|catch|true|false|null|undefined)\b)|(?<nu>\b\d+(?:\.\d+)?\b)|(?<fn>[A-Za-z_$][\w$]*(?=\())|(?<pr>(?<=\.)[A-Za-z_$][\w$]*)|(?<pu>[{}()[\];,.:])|(?<op>[=+\-*/<>!?&|]+)/g)
const css = by(/(?<co>\/\*[\s\S]*?\*\/)|(?<kw>@[\w-]+[^{;]*)|(?<tg>[^\s{};:]+(?=[^{};]*\{))|(?<pr>[\w-]+(?=\s*:))|(?<nu>#[0-9A-Fa-f]{3,8}\b|(?<![\w-])-?\d*\.?\d+(?:px|em|rem|fr|vw|vh|ms|s|%)?(?![\w-]))|(?<pu>[{}:;,])/g)
const json = by(/(?<pr>"(?:\\.|[^"\\])*"(?=\s*:))|(?<st>"(?:\\.|[^"\\])*")|(?<nu>-?\b\d+(?:\.\d+)?\b)|(?<kw>\b(?:true|false|null)\b)|(?<pu>[{}[\],:…])/g)
const sh = by(/(?<co>(?<=^|\s)#.*)|(?<st>"[^"]*"|'[^']*')|(?<at>(?<=\s)--?[a-z][\w-]*)|(?<fn>^[\w./-]+)/gm)
const words = by(/(?<tg>^#+ .*)|(?<st>`[^`\n]+`)|(?<pu>^\s*(?:-|\d+\.)(?= ))/gm), md = text => text.split('\n').map(line => /^ {5,}\S/.test(line) ? line.match(/^ +/)[0] + sh(line.trimStart()) : words(line)).join('\n')
const tags = by(/(?<co><!--[\s\S]*?-->)|(?<kw><!doctype [^>]*>)|(?<tg><\/?[a-z][\w-]*|(?<=[\w"'\s/-])>|(?<=<[a-z]+)>)|(?<at>[\w-]+(?==["']))|(?<st>(?<==)"[^"]*")/gi)
const html = text => text.split(/((?<=<style[^>]*>)[\s\S]*?(?=<\/style>)|(?<=<script[^>]*>)[\s\S]*?(?=<\/script>))/).map((part, i, all) => i % 2 === 0 ? tags(part) : /<style[^>]*>$/.test(all[i - 1]) ? css(part) : js(part)).join('')
// What a command answers: what passed, what failed, a place in a file, a text between quotes.
const answer = by(/(?<good>(?<=^ {2})ok(?=  ))|(?<bad>(?<=^ {2})FAIL(?=  )|^error \w+)|(?<at>[\w./-]+\.(?:flet|ts|html|css):\d+(?::\d+)?)|(?<st>"(?:\\.|[^"\\\n])*")/gm)

const LANGUAGES = { js, css, json, sh, md, html, answer, flet: js, text: safe }
export const paint = (text, type) => (LANGUAGES[type] ?? safe)(text)

// The painted text cut into lines, so that a line can carry a number or a mark; a colour that goes on is closed and opened again.
export const lines = painted => {
  let open = ''
  return painted.split('\n').map(line => {
    const whole = open + line; open = ''
    for (const [tag] of whole.matchAll(/<span[^>]*>|<\/span>/g)) open = tag === '</span>' ? '' : tag
    return whole + (open && '</span>')
  })
}
