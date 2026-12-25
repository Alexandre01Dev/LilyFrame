// The reader of page tests. The same small language as FrogLight's own tests, the same rules and the same words when something is wrong:
// a port of lilyframe's native/froglight/src/pwtest.rs, compared with the real one in check/. Nothing here is run as JavaScript.
//   read(source)            → [{ name, line, body: [{ value, line, from, to }] }], or throws an Unreadable
//   step(statement, page)   → { done, acts } | { wait: 'why' } | { stop: 'why' }, with what the hand needs to show it (`verb`, `locator`, `nodes`, `got`…)
// `page` answers for the page being tested (page.js): find, box, text, value, off, checked, focused, view, scroll.

export class Unreadable extends Error { constructor(line, why) { super(line ? `line ${line}: ${why}` : why); this.line = line } }
export class Refused extends Error {}

// ---- a text as the tool writes it between quotes (Rust's own way), a token as it names it
const UNSEEN = /[\p{C}\p{Zl}\p{Zp}\p{Zs}]/u, SHORT = { '"': '\\"', '\\': '\\\\', '\n': '\\n', '\r': '\\r', '\t': '\\t', '\0': '\\0' }
export const quoted = s => `"${[...s].map(c => SHORT[c] ?? (c !== ' ' && UNSEEN.test(c) ? `\\u{${c.codePointAt(0).toString(16)}}` : c)).join('')}"`
const number = n => Number.isInteger(n) ? n + '.0' : String(n)
const named = t => !t ? 'None' : `Some(${t.is === 'id' ? `Id(${quoted(t.v)})` : t.is === 'str' ? `Str(${quoted(t.v)})` : t.is === 'num' ? `Num(${number(t.v)})` : t.is === 'arrow' ? 'Arrow' : `P('${t.v}')`})`

// ---- words and signs, each with its line and where it is in the text
const SPACE = /\p{White_Space}/u, LETTER = /[\p{Alphabetic}_$]/u, WORD = /[\p{Alphabetic}\p{N}_$]/u, DIGIT = /[0-9]/
function cut(source) {
  const c = [...source], at = [0], out = []; for (const x of c) at.push(at.at(-1) + x.length)
  let i = 0, line = 1; const put = (is, v, start, l = line) => out.push({ is, v, line: l, from: at[start], to: at[i] })
  while (i < c.length) {
    const x = c[i], start = i
    if (x === '\n') { line++; i++ } else if (SPACE.test(x)) i++
    else if (x === '/' && c[i + 1] === '/') while (i < c.length && c[i] !== '\n') i++
    else if (x === '/' && c[i + 1] === '*') { i += 2; while (i + 1 < c.length && !(c[i] === '*' && c[i + 1] === '/')) { if (c[i] === '\n') line++; i++ } i += 2 }
    else if (x === '"' || x === "'" || x === '`') {
      let s = ''; i++
      while (i < c.length && c[i] !== x) { if (c[i] === '\\' && i + 1 < c.length) { i++; s += { n: '\n', t: '\t' }[c[i]] ?? c[i] } else s += c[i]; i++ }
      if (i >= c.length) throw new Unreadable(line, 'a string is not closed')
      i++; put('str', s, start)
    } else if (DIGIT.test(x) || x === '-' && DIGIT.test(c[i + 1] ?? '')) {
      i++; while (i < c.length && /[0-9._]/.test(c[i])) i++
      const text = c.slice(start, i).filter(d => d !== '_').join(''), n = Number(text)
      if (Number.isNaN(n)) throw new Unreadable(line, `bad number ${text}`)
      put('num', n, start)
    } else if (LETTER.test(x)) { while (i < c.length && WORD.test(c[i])) i++; put('id', c.slice(start, i).join(''), start) }
    else if (x === '=' && c[i + 1] === '>') { i += 2; put('arrow', '=>', start) }
    else if ('(){}[].,;:='.includes(x)) { i++; put('sign', x, start) }
    else throw new Unreadable(line, `unexpected '${x}'`)
  }
  return out
}

// ---- values: a text, a number, true or false, an object { name: … }, a chain a.b(x).c
class Words {
  constructor(t) { this.t = t; this.i = 0 }
  get next() { return this.t[this.i] }
  get line() { return (this.next ?? this.t.at(-1))?.line ?? 0 }
  get before() { return this.t[this.i - 1]?.to ?? 0 }
  is(sign) { return this.next?.is === 'sign' && this.next.v === sign }
  eat(sign) { return this.is(sign) && !!++this.i }
  fail(why) { throw new Unreadable(this.line, why) }
  want(sign) { this.eat(sign) || this.fail(`'${sign}' expected, found ${named(this.next)}`) }
  id() { return this.next?.is === 'id' ? this.t[this.i++].v : null }
  args() { const v = []; while (!this.eat(')')) { v.push(this.value()); if (!this.eat(',')) { this.want(')'); break } } return v }
  value() {
    if (this.next?.is === 'id' && this.next.v === 'await') this.i++
    const t = this.next, from = t?.from
    if (t?.is === 'str' || t?.is === 'num') { this.i++; return { is: t.is, v: t.v, from, to: t.to } }
    if (this.eat('{')) {
      const v = []
      while (!this.eat('}')) {
        const k = this.next; if (k?.is !== 'id' && k?.is !== 'str') this.fail(`a field name expected, found ${named(k)}`)
        this.i++; this.want(':'); v.push([k.v, this.value()]); if (!this.eat(',')) { this.want('}'); break }
      }
      return { is: 'object', v, from, to: this.before }
    }
    if (t?.is === 'id') {
      this.i++; if (t.v === 'true' || t.v === 'false') return { is: 'bool', v: t.v === 'true', from, to: t.to }
      const v = [{ name: t.v, args: null, from, to: t.to }]
      for (;;) {
        if (this.eat('(')) { v.at(-1).args = this.args(); v.at(-1).to = this.before }
        else if (this.eat('.')) { const start = this.next?.from; v.push({ name: this.id() ?? this.fail("a name expected after '.'"), args: null, from: start, to: this.before }) }
        else return { is: 'chain', v, from, to: this.before }
      }
    }
    this.fail(`a value expected, found ${named(t)}`)
  }
  // `) {` as Froglet writes it, or `, async ({ page }) => {` as Playwright does: up to the brace
  body() {
    const open = () => this.is('{') || this.fail("'{' expected")
    if (this.eat(')')) return open()
    while (this.next) if (this.t[this.i++].is === 'arrow') return open()
    throw new Unreadable(0, 'a test without a body')
  }
  block(known) {
    const out = []; this.want('{')
    while (!this.eat('}')) {
      if (!this.next) throw new Unreadable(0, 'a block is not closed')
      if (this.eat(';')) continue
      const { line, next: { from, is, v } } = this
      if (is === 'id' && /^(const|let|var|val)$/.test(v)) {
        this.i++; const name = this.id(); if (name === null) throw new Unreadable(line, 'a name expected')
        if (this.eat(':')) this.id()
        this.want('='); known.push([name, put(this.value(), known)]); continue
      }
      const value = put(this.value(), known); out.push({ value, line, from, to: this.before })
    }
    return out
  }
}
// a chain that begins with a known name gets that name's chain in front of it
function put(value, known) {
  if (value.is === 'object') return { ...value, v: value.v.map(([k, x]) => [k, put(x, known)]) }
  if (value.is !== 'chain') return value
  const base = value.v[0].args === null && known.findLast(([n]) => n === value.v[0].name)?.[1]
  if (base?.is === 'chain') return { ...value, v: [...base.v, ...value.v.slice(1)] }
  return { ...value, v: value.v.map(c => ({ ...c, args: c.args?.map(x => put(x, known)) ?? null })) }
}

/** The tests of a file. */
export function read(source) {
  const w = new Words(cut(source)), tests = [], known = []
  while (w.next) {
    if (w.eat(';')) continue
    const start = w.next, word = w.id()
    if (word === 'import') { while (w.next && !w.eat(';')) w.i++ }
    else if (word === 'test') {
      if (w.eat('.')) { // test.describe("a group", () => { … }) is read as the tests in it
        const what = w.id() ?? ''; if (what !== 'describe') w.fail(`test.${what} is not supported`)
        w.want('('); if (w.next?.is === 'str') w.i++
        w.body(); w.want('{'); continue
      }
      w.want('('); const name = w.next; if (name?.is !== 'str') w.fail(`a test name expected, found ${named(name)}`)
      w.i++; w.body(); const body = w.block(known); tests.push({ name: name.v, line: start.line, from: start.from, to: w.before, body }); w.eat(')')
    } else if (word === null && w.eat('}')) w.eat(')')
    else w.fail(word === null ? `unexpected ${named(w.next)}` : `\`test("…") { … }\` expected, found ${word}`)
  }
  if (!tests.length) throw new Unreadable(0, 'no test in the file')
  return tests
}

// ---- locators: what is looked for, in order, then which one of those found
const str = v => v?.is === 'str' ? v.v : undefined, num = v => v?.is === 'num' ? v.v : undefined
const field = (v, name) => v?.is === 'object' ? v.v.find(([k]) => k === name)?.[1] : undefined
const refuse = why => { throw new Refused(why) }

/** A locator as the tool writes it in its messages. */
export const said = l => l.parts.map(({ by, text, name }) => by === 'css' ? `locator(${quoted(text)})` : by === 'has' ? `filter({ hasText: ${quoted(text)} })`
  : by === 'role' ? `getByRole(${quoted(text)}${name === undefined ? '' : `, { name: ${quoted(name)} }`})` : `getBy${{ text: 'Text', label: 'Label', hint: 'Placeholder', id: 'TestId' }[by]}(${quoted(text)})`).join('') + (l.nth === null ? '' : `.nth(${l.nth})`)

function locator(chain) {
  const parts = []; let nth = null, k = 1
  for (; k < chain.length; k++) {
    const { name, args } = chain[k], a = args ?? [], text = () => str(a[0]) ?? refuse(`${name}: a string expected`), exact = field(a[1], 'exact')?.v === true
    if (name === 'locator') { parts.push({ by: 'css', text: text() }); const has = str(field(a[1], 'hasText')); if (has !== undefined) parts.push({ by: 'has', text: has }) }
    else if (name === 'getByRole') parts.push({ by: 'role', text: text(), name: str(field(a[1], 'name')), exact })
    else if (/^getBy(Text|Label|Placeholder|TestId)$/.test(name)) parts.push({ by: { Text: 'text', Label: 'label', Placeholder: 'hint', TestId: 'id' }[name.slice(5)], text: text(), exact })
    else if (name === 'filter') parts.push({ by: 'has', text: str(field(a[0], 'hasText')) ?? refuse('filter: { hasText } expected') })
    else if (name === 'first') nth = 0
    else if (name === 'last') nth = -1
    else if (name === 'nth') nth = Math.trunc(num(a[0]) ?? refuse('nth: a number expected'))
    else break
  }
  if (!parts.length) refuse(`a locator expected after page, found .${chain[1]?.name ?? ''}`)
  return [{ parts, nth }, k]
}

// ---- one statement on the page as it is now
export const norm = s => s.split(/\p{White_Space}+/u).filter(Boolean).join(' ')

// the one element an action needs: seen, not disabled, brought into view
function target(page, l) {
  const nodes = page.find(l), at = said(l), no = (key, why) => ({ [key]: `${at}: ${why}`, locator: l, nodes })
  if (!nodes.length) return no('wait', 'no element')
  if (nodes.length > 1) return no('stop', `${nodes.length} elements (strict mode: add .first() or narrow it)`)
  const box = page.box(nodes[0]); if (!box) return no('wait', 'not visible')
  if (page.off(nodes[0])) return no('wait', 'disabled')
  const y = box.y + box.h / 2; if (y < 0 || y > page.view().h) { page.scroll(y); return no('wait', 'scrolled into view') }
  return { nodes, node: nodes[0], box }
}

const click = (x, y, count = 1) => ({ do: 'click', x, y, count }), press = keys => ({ do: 'press', keys }), type = text => ({ do: 'type', text }), move = (x, y) => ({ do: 'move', x, y })
const picture = (path, clip = null) => ({ do: 'picture', path, clip })

function call(chain, page) {
  const { name = '', args } = chain[1] ?? {}, a = args ?? []
  const path = v => str(v[0]) ?? str(field(v[0], 'path')) ?? refuse('screenshot: a path')
  switch (name) {
    case 'goto': case 'waitForLoadState': case 'bringToFront': return { done: true, verb: name, acts: [] }
    case 'waitForTimeout': return { done: true, verb: name, acts: [{ do: 'nothing', ms: num(a[0]) ?? 0 }] }
    case 'setViewportSize': {
      if (!a.length) refuse('setViewportSize({ width, height })')
      return { done: true, verb: name, acts: [{ do: 'size', w: num(field(a[0], 'width')) ?? refuse('width expected'), h: num(field(a[0], 'height')) ?? refuse('height expected') }] }
    }
    case 'screenshot': return { done: true, verb: name, acts: [picture(path(a))] }
    case 'mouse': case 'keyboard': {
      const { name: verb, args } = chain[2] ?? refuse('page.mouse / page.keyboard: a method expected'), b = args ?? [], x = () => num(b[0]) ?? refuse('x'), y = () => num(b[1]) ?? refuse('y')
      const act = { 'mouse.click': () => click(x(), y()), 'mouse.dblclick': () => click(x(), y(), 2), 'mouse.move': () => move(x(), y()), 'keyboard.press': () => press(str(b[0]) ?? refuse('a key')), 'keyboard.type': () => type(str(b[0]) ?? refuse('a text')) }
      act['keyboard.insertText'] = act['keyboard.type']
      return { done: true, verb: `${name}.${verb}`, acts: [(act[`${name}.${verb}`] ?? refuse(`page.${name}.${verb} is not supported`))()] }
    }
  }
  const [l, k] = locator(chain), { name: verb, args: given } = chain[k] ?? refuse(`${said(l)}: an action expected`), b = given ?? [], about = { verb, locator: l, args: b }
  if (verb === 'screenshot') { const to = path(b), t = target(page, l); return t.box ? { done: true, ...about, ...t, acts: [picture(to, t.box)] } : { ...about, ...t } }
  if (verb === 'waitFor') { const nodes = page.find(l); return nodes.some(n => page.box(n)) ? { done: true, ...about, nodes, acts: [] } : { ...about, nodes, wait: `${said(l)}: not visible` } }
  const t = target(page, l); if (!t.box) return { ...about, ...t }
  const x = t.box.x + t.box.w / 2, y = t.box.y + t.box.h / 2, on = click(x, y), empty = [on, press('ControlOrMeta+A'), press('Backspace')]
  const acts = {
    click: () => [on], dblclick: () => [click(x, y, 2)], hover: () => [move(x, y)], focus: () => [on],
    check: () => page.checked(t.node) ? [] : [on], uncheck: () => page.checked(t.node) ? [on] : [],
    fill: () => { const text = str(b[0]) ?? refuse('fill: a text'); return text ? [...empty, type(text)] : empty }, clear: () => empty,
    type: () => [on, type(str(b[0]) ?? refuse('a text'))], press: () => [on, press(str(b[0]) ?? refuse('a key'))],
  }
  acts.pressSequentially = acts.type
  if (!Object.hasOwn(acts, verb)) refuse(`${said(l)}.${verb}() is not supported`)
  return { done: true, ...about, ...t, acts: acts[verb]() }
}

function expect(chain, page) {
  const subject = chain[0].args?.[0] ?? refuse('expect(…) needs a subject'), not = chain[1]?.name === 'not' && chain[1].args === null
  const { name: verb, args } = chain[not ? 2 : 1] ?? refuse('expect(…): a matcher expected'), a = args ?? []
  if (subject.is !== 'chain') refuse('expect: a page or a locator')
  if (subject.v.length === 1 && subject.v[0].name === 'page') {
    if (verb !== 'toHaveScreenshot') refuse(`expect(page).${verb} is not supported`)
    return { done: true, verb, acts: [{ do: 'compare', path: str(a[0]) ?? refuse('toHaveScreenshot: a file') }] }
  }
  if (subject.v[0].name !== 'page') refuse('expect: a locator of page expected')
  const [l] = locator(subject.v), nodes = page.find(l), want = str(a[0]), seen = nodes.some(n => page.box(n))
  const one = f => nodes.length === 1 ? f(nodes[0]) : [false, `${said(l)}: ${nodes.length ? `${nodes.length} elements (strict mode)` : 'no element'}`]
  const text = why => want ?? refuse(why), same = (have, ok) => [ok, quoted(have)]
  const count = [`${nodes.length} elements`], answers = {
    toBeVisible: () => [seen, seen ? 'visible' : nodes.length ? 'hidden' : 'no element'],
    toBeHidden: () => [!seen, seen ? 'visible' : 'hidden'],
    toBeAttached: () => [nodes.length > 0, ...count],
    toHaveCount: () => { const n = Math.max(0, Math.trunc(num(a[0]) ?? refuse('toHaveCount: a number'))); return [nodes.length === n, ...count] },
    toHaveText: () => { const w = text('a text expected'); return one(n => { const have = norm(page.text(n)); return same(have, have === norm(w)) }) },
    toContainText: () => { const w = text('a text expected'); return one(n => { const have = norm(page.text(n)); return same(have, have.includes(norm(w))) }) },
    toHaveValue: () => { const w = text('a value expected'); return one(n => { const have = page.value(n); return same(have, have === w) }) },
    toBeChecked: () => one(n => [page.checked(n), `checked: ${page.checked(n)}`]),
    toBeDisabled: () => one(n => [page.off(n), `disabled: ${page.off(n)}`]), toBeEnabled: () => one(n => [!page.off(n), `disabled: ${page.off(n)}`]),
    toBeFocused: () => one(n => [page.focused(n), `focused: ${page.focused(n)}`]),
  }
  if (!Object.hasOwn(answers, verb)) refuse(`expect(locator).${verb} is not supported`)
  const [ok, got] = answers[verb](), about = { verb, not, args: a, locator: l, nodes, got, expects: true }
  return ok !== not ? { done: true, ...about, acts: [] } : { ...about, wait: `expect(${said(l)})${not ? '.not' : ''}.${verb}(${want === undefined ? '' : quoted(want)}) : got ${got}` }
}

/** What a statement looks for on the page, whatever it does with it: { locator, from, to } where its words are written; null when it looks for nothing. */
export function aim({ value }) {
  const chain = value.is === 'chain' && (value.v[0].name === 'expect' ? value.v[0].args?.[0]?.v : value.v)
  if (!Array.isArray(chain) || chain[0].name !== 'page') return null
  try { const [l, k] = locator(chain); return { locator: l, from: chain[1].from, to: chain[k - 1].to } } catch { return null }
}

/** What a statement does on the page as it is now: done, to try again (`wait`), or wrong whatever comes (`stop`). */
export function step({ value }, page) {
  try {
    if (value.is !== 'chain') refuse('a statement expected')
    const root = value.v[0].name
    return root === 'page' ? call(value.v, page) : root === 'expect' ? expect(value.v, page) : refuse(`\`${root}\` is not known here (page, expect)`)
  } catch (e) { if (e instanceof Refused) return { stop: e.message, refused: true }; throw e }
}
