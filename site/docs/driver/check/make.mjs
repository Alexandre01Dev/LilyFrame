// node make.mjs : writes, for each example page, the tests of the comparison. `<page>.<lang>.test.flet` is the example's own test, then the same with one thing changed at a
// time, as a visitor changes it. `<page>.<lang>.read.test.flet` uses the page once, then asks for the count and the text of everything on it, on that same page.
import { readFileSync, writeFileSync } from 'node:fs'
import { read } from '../reader.js'

const at = name => new URL(name, import.meta.url), PAGES = ['telegram', 'boats', 'berth']
const ASK = ['page.locator("html")', 'page.locator("body")', 'page.locator("h1")', 'page.locator("header")', 'page.locator("form")', 'page.locator("label")', 'page.locator("input")', 'page.locator("button")', 'page.locator("p")', 'page.locator("li")', 'page.locator("ul")', 'page.locator("ol")', 'page.locator("li").first()', 'page.locator("li").last()', 'page.locator("b")', 'page.locator("i")', 'page.locator("span")', 'page.locator("svg")', 'page.locator("#count")', 'page.locator("#total")', 'page.locator("#none")', 'page.locator("#answer")', 'page.locator("#hull")', 'page.getByRole("heading")', 'page.getByRole("list")', 'page.getByRole("listitem")', 'page.getByRole("textbox")', 'page.getByRole("button")', 'page.getByRole("banner")', 'page.getByText("Heron")', 'page.getByText("HERON")', 'page.getByText("oak")', 'page.getByText("12")', 'page.getByText("e")', 'page.getByText("3", { exact: true })']

for (const name of PAGES) for (const lang of ['en', 'fr']) {
  const source = readFileSync(at(`../pages/${lang}/${name}.test.flet`), 'utf8'), out = [source]
  for (const t of read(source)) {
    const text = source.slice(t.from, t.to), start = t.from, put = (what, from, to, by) => out.push(text.slice(0, from - start) + by + text.slice(to - start)).toString() && (out[out.length - 1] = out.at(-1).replace(/^test\("[^"]*"/, () => `test(${JSON.stringify(`${out.length} ${what}`).replace(/\\"/g, "'")}`))
    const values = []; const walk = v => { if (v.is === 'str' || v.is === 'num') values.push(v); else if (v.is === 'object') v.v.forEach(([, x]) => walk(x)); else if (v.is === 'chain') v.v.forEach(c => c.args?.forEach(walk)) }
    for (const line of t.body) { walk(line.value); put(`without line ${line.line}`, line.from, line.to, '') }
    for (const v of values) {
      const was = source.slice(v.from, v.to)
      if (v.is === 'num') { put(`${v.v + 1}`, v.from, v.to, String(v.v + 1)); continue }
      put(`${v.v} cut`, v.from, v.to, `"${v.v.slice(0, -1)}"`); put(`${v.v} small`, v.from, v.to, `"${v.v.toLowerCase()}"`); put(`${v.v} nothing`, v.from, v.to, '""')
    }
    const last = t.body.at(-1), l = source.slice(last.from, last.to)
    for (const [a, b] of [['toHaveText', 'not.toHaveText'], ['toHaveText', 'toContainText'], ['toHaveText', 'toHaveValue'], ['toBeHidden()', 'toBeVisible()'], ['toBeHidden()', 'toBeAttached()']]) if (l.includes(a)) put(b, last.from, last.to, l.replace(a, b))
  }
  writeFileSync(at(`${name}.${lang}.test.flet`), out.join('\n\n') + '\n')
  const [first] = read(source); let n = 0
  writeFileSync(at(`${name}.${lang}.read.test.flet`), `${source.slice(first.from, first.to)}\n\n${ASK.flatMap(a => [`test("${++n} count") { expect(${a}).toHaveCount(99); }`, `test("${n} text") { expect(${a}).toHaveText("?"); }`, `test("${n} seen") { expect(${a}).toBeHidden(); }`]).join('\n')}\n`)
}
