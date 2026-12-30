// What the section "made" shows, taken from the files themselves: node site/home/tools/made.mjs, which site/home/top/build.sh runs once the top of the page
// is compiled. It writes sections/made/facts.js: how much was written, what frog made of it, what is left once compressed, and the pink button of the first screen in both.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
const here = new URL('.', import.meta.url), at = p => new URL(p, here), stage = at('../../design/built/.stage/ecrans-page/'), read = u => readFileSync(u, 'utf8')
const files = readdirSync(stage).filter(f => /\.(fletx|moss)$/.test(f)), lines = files.reduce((n, f) => n + read(new URL(f, stage)).split('\n').filter(l => l.trim()).length, 0)
const js = readFileSync(at('../top/main.js')), sheet = readFileSync(at('../top/main.css')), text = js.toString('utf8'), css = sheet.toString('utf8'), packed = [gzipSync(js, { level: 9 }), gzipSync(sheet, { level: 9 })]
const fail = what => { throw Error(`made: ${what} is not found: the section shows a piece that has changed`) }
/** From `i`, one whole definition of the generated code: up to the comma or the semicolon that no bracket holds. */
const whole = i => { let deep = 0, quote = ''; for (let k = i; k < text.length; k++) { const c = text[k]; if (quote) { if (c === '\\') k++; else if (c === quote) quote = ''; continue } if ('"\'`'.includes(c)) quote = c; else if ('([{'.includes(c)) deep++; else if (')]}'.includes(c)) deep--; else if (!deep && (c === ',' || c === ';')) return text.slice(i, k) } }
const named = n => { const i = text.search(new RegExp(`(?<=[,;\\s])${n.replace(/\$/g, '\\$')}=`)); return i < 0 ? fail(n) : whole(i) }
// the button: where the first screen asks for it, then the function that makes it, then its face
const says = text.indexOf('("Modifier une page","Change a page")'); if (says < 0) fail('the button')
const from = Math.max(text.lastIndexOf(',$', says), text.lastIndexOf(',_', says)) + 1, call = whole(from), maker = named(call.match(/=>([\w$]+)\(/)?.[1] ?? fail('what makes the button')), face = named(maker.match(/"class",([\w$]+)\(/)?.[1] ?? fail('its face'))
const around = [text.slice(Math.max(0, from - 1500), from), text.slice(from + call.length, from + call.length + 1500)]
const first = read(new URL('first.fletx', stage)).split('\n').find(l => l.includes('"Modifier une page"'))?.trim() ?? fail('the button in first.fletx'), button = read(new URL('button.fletx', stage)), i = button.indexOf('export fun ButtonTo('), makes = i < 0 ? fail('ButtonTo') : button.slice(i, button.indexOf('\n}', i) + 2)
// its style in MOSS, the middle of it left out, and the rules of the pink that come from it
const moss = read(new URL('button.moss', stage)), j = moss.indexOf('style button-face {'), style = j < 0 ? fail('its style') : moss.slice(j, moss.indexOf('\n}', j) + 2).split('\n'), cut = style.findIndex(l => /^\s+line-height/.test(l)) + 1, pink = style.findIndex(l => /^\s+variant main/.test(l))
if (cut < 2 || pink < 0) fail('the pink of its style'); const worn = [...style.slice(0, cut), '    …', ...style.slice(pink, pink + 4), '        …', '    }', '}'].join('\n')
const rules = (face.match(/a&&\(d\+="([^"]+)"/)?.[1] ?? fail('its pink classes')).trim().split(' ').flatMap(c => css.match(new RegExp(`\\.${c}[^{}]*\\{[^}]*\\}`)) ?? []).join('')
writeFileSync(at('../sections/made/facts.js'), `// Written by ../../tools/made.mjs from the files of the page: never by hand.\nexport const FACTS = ${JSON.stringify({ files: files.length, lines, js: js.length + sheet.length, packed: packed[0].length + packed[1].length, first, makes, worn, call, maker, face, rules, around, bytes: packed[0].subarray(0, 4096).toString('base64') }, null, 1)}\n`)
console.log(`${files.length} files, ${lines} lines, ${js.length + sheet.length} bytes made, ${packed[0].length + packed[1].length} once compressed\n${call}\n${maker}\n${rules}\n${worn}`)
