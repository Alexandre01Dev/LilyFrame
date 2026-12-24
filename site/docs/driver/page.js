// The page being tested, in a frame of the browser, answering as FrogLight's own pages answer its tests: which elements exist, their text, role and name
// (the same rules as native/froglight/src/pwtest.rs, white space and hidden elements included), then the user's acts: a pointer, a keyboard, a focus.
//   const page = await open(frame, html, base)     a fresh page; page.find(locator), page.text(node)…, page.act(act), page.pass(ms), page.free()
import { norm } from './reader.js'

// ---- time belongs to the test: the page's timers go forward only when `pass` says so, so that a pause stops them and a long wait can be played faster.
// A form without a script of its own goes nowhere, as in FrogLight
const CLOCK = `<script>{const N={s:setTimeout.bind(window),c:clearTimeout.bind(window),i:setInterval.bind(window),d:clearInterval.bind(window)},Q=new Map;let t=0,n=1e6
const at=(f,ms,a,every)=>(Q.set(++n,{f,a,every,at:t+Math.max(every?4:0,+ms||0)}),n),off=k=>{Q.delete(k);N.c(k)}
window.setTimeout=(f,ms,...a)=>at(f,ms,a);window.setInterval=(f,ms,...a)=>at(f,ms,a,Math.max(4,+ms||0));window.clearTimeout=window.clearInterval=off
window.clock={pass(ms){t+=ms;for(let k=0;k<999;k++){const q=[...Q].filter(([,q])=>q.at<=t).sort((a,b)=>a[1].at-b[1].at)[0];if(!q)break;const[i,o]=q;if(o.every)o.at+=o.every;else Q.delete(i);o.f(...o.a)}},
free(){Object.assign(window,{setTimeout:N.s,clearTimeout:N.c,setInterval:N.i,clearInterval:N.d});for(const[,o]of Q)o.every?N.i(o.f,o.every,...o.a):N.s(o.f,o.at-t,...o.a);Q.clear()}};addEventListener('submit',e=>e.preventDefault())}</script>`

const FIELD = 'input:not([type=button],[type=submit],[type=reset],[type=checkbox],[type=radio],[type=range],[type=color],[type=file],[type=image],[type=hidden]),textarea', HELD = 'iframe,frame,object,embed,video,audio,input,select,textarea'
const ROLES = { button: 'button', h1: 'heading', h2: 'heading', h3: 'heading', h4: 'heading', h5: 'heading', h6: 'heading', img: 'img', ul: 'list', ol: 'list', li: 'listitem', nav: 'navigation', main: 'main', header: 'banner', footer: 'contentinfo', table: 'table', tr: 'row', td: 'cell', th: 'columnheader', dialog: 'dialog', textarea: 'textbox', input: 'textbox', select: 'combobox', progress: 'progressbar', meter: 'meter' }
const TYPES = { checkbox: 'checkbox', radio: 'radio', range: 'slider', button: 'button', submit: 'button', reset: 'button' }
const KEYS = { down: 'ArrowDown', up: 'ArrowUp', left: 'ArrowLeft', right: 'ArrowRight', enter: 'Enter', tab: 'Tab', escape: 'Escape', space: ' ', backspace: 'Backspace', delete: 'Delete', home: 'Home', end: 'End', pageup: 'PageUp', page_up: 'PageUp', pagedown: 'PageDown', page_down: 'PageDown', insert: 'Insert', comma: ',', minus: '-', period: '.', slash: '/', backquote: '`', equal: '=', semicolon: ';' }

export function open(frame, html, base) {
  const top = /<head[^>]*>/i.exec(html) ?? /<html[^>]*>/i.exec(html) ?? /<!doctype[^>]*>/i.exec(html), at = top ? top.index + top[0].length : 0, page = {}
  const put = () => { frame.srcdoc = `${html.slice(0, at)}<base href="${base}">${CLOCK}${html.slice(at)}` }, ours = () => { try { return !!frame.contentWindow.clock } catch { return false } }
  return new Promise(done => { // a link that is followed opens the page anew: the same object is then about the new one
    let left = 0; frame.onload = () => { if (ours()) { Object.defineProperties(page, Object.getOwnPropertyDescriptors(tested(frame))); done(page) } else if (left++ < 9) put() }; put()
  })
}

function tested(frame) {
  const win = frame.contentWindow, doc = frame.contentDocument, look = e => win.getComputedStyle(e), tag = e => e.localName, id = e => e.id || tag(e)
  let focus = null, over = null, down = null, all = false

  // ---- which elements there are: what is in one that is not shown makes none, but for fields and frames and what is around them
  const shut = e => e.parentElement?.localName === 'details' && !e.parentElement.open && e !== e.parentElement.querySelector(':scope > summary')
  const shown = e => look(e).display !== 'none' && !shut(e)
  function under(e, out = [], inside = !lit(e)) {
    for (const c of e.children) { if (inside && !c.matches(HELD) && !c.querySelector(HELD)) continue; out.push(c); if (!(c instanceof win.SVGElement)) under(c, out, inside || !shown(c)) }
    return out
  }
  const lit = e => { for (let p = e; p; p = p.parentElement) if (!shown(p)) return false; return true }

  // in a line of text, or on its own: what is taken out of the flow stays what its tag makes it
  const lined = e => { const { display, position } = look(e); return tag(e) === 'br' || /^inline|contents/.test(display) || /absolute|fixed/.test(position) && /^(a|abbr|b|cite|code|em|i|img|input|kbd|label|mark|q|s|samp|select|small|span|strong|sub|sup|svg|textarea|time|u|var|button)$/.test(tag(e)) }

  // ---- the text of an element: its lines' spaces kept, those between two blocks dropped, a field's own words, a numbered list's numbers
  const CASES = { uppercase: s => s.toUpperCase(), lowercase: s => s.toLowerCase(), capitalize: s => s.replace(/(^|\s)(\p{L})/gu, (_, a, b) => a + b.toUpperCase()) }
  function text(e) {
    if (e.matches(FIELD)) return e.value || e.placeholder || ''
    if (tag(e) === 'select') return e.selectedOptions[0]?.text ?? ''
    if (tag(e) === 'input') return /^(button|submit|reset)$/.test(e.type) ? e.value : ''
    if (tag(e) === 'br') return '\n'
    if (!lit(e) || e.matches('svg,img,video,audio,canvas,iframe,script,style,progress,meter')) return ''
    const own = look(e), items = /flex|grid/.test(own.display), change = CASES[own.textTransform] ?? (s => s), parts = []
    for (const n of e.childNodes) {
      if (n.nodeType === 3) { const s = change(/^pre/.test(own.whiteSpace) ? n.data : n.data.replace(/[ \t\n\r\f]+/g, ' ')); if (items ? s.trim() : s) parts.push({ s: items ? s.trim() : s, blank: !s.trim() }) }
      else if (n.nodeType === 1 && shown(n)) parts.push({ s: text(n), block: !lined(n) })
    }
    // white space alone between two blocks is nothing
    const kept = []; let run = []; const end = () => { if (!parts.some(p => p.block) || run.some(p => !p.blank)) kept.push(...run); run = [] }
    for (const p of parts) if (p.block) { end(); kept.push(p) } else run.push(p)
    end()
    const mark = own.display === 'list-item' && own.listStyleType === 'decimal' ? `${[...e.parentElement.children].filter(c => tag(c) === 'li').indexOf(e) + (e.parentElement.start || 1)}. ` : ''
    return mark + kept.map(p => p.s).join('')
  }

  // ---- role and name, as the tests know them: by the tag; a label that names its field by `for`; else the text
  const role = e => tag(e) === 'a' ? (e.hasAttribute('href') ? 'link' : '') : tag(e) === 'input' ? TYPES[e.type] ?? 'textbox' : ROLES[tag(e)] ?? ''
  const name = (e, there) => { const l = e.matches(FIELD) && there.find(m => tag(m) === 'label' && m.htmlFor === id(e)); return norm(text(l || e)) }
  const has = (have, want, exact) => { const [h, w] = [norm(have), norm(want)]; return exact ? h === w : h.toLowerCase().includes(w.toLowerCase()) }
  const innermost = (e, t, exact) => has(text(e), t, exact) && ![...e.children].some(c => has(text(c), t, exact))

  // one part of a selector: tag, #id, [name=value], text=…; a space goes down the tree, nothing else is known
  function fits(e, part) {
    if (part.startsWith('text=')) return innermost(e, part.slice(5).replace(/^"+|"+$/g, ''), false)
    const cut = part.indexOf('['), head = cut < 0 ? part : part.slice(0, cut), [t, i] = head.includes('#') ? [head.slice(0, head.indexOf('#')), head.slice(head.indexOf('#') + 1)] : [head, null]
    if (t && t !== '*' && tag(e) !== t.toLowerCase() || i !== null && id(e) !== i) return false
    if (cut < 0) return true
    const inside = part.slice(cut + 1).replace(/\]+$/, ''), eq = inside.indexOf('='), k = (eq < 0 ? inside : inside.slice(0, eq)).trim(), v = eq < 0 ? null : inside.slice(eq + 1).trim().replace(/^["']+|["']+$/g, '')
    const have = k === 'id' || k === 'data-testid' || k === 'data-test-id' ? id(e) : k === 'name' ? (e.matches(FIELD) ? e.name : id(e)) : k === 'href' ? (tag(e) === 'a' ? e.getAttribute('href') : null) : k === 'placeholder' ? (e.matches(FIELD) ? e.placeholder : null) : k === 'role' ? role(e) : null
    return have !== null && (v === null || have === v)
  }
  const real = list => { const r = list.filter(e => e.id && e.id.toLowerCase() !== tag(e)); return r.length ? r : list }, byId = part => !part.startsWith('text=') && (part.split('[')[0].includes('#') || /\[(id|data-testid|data-test-id)/.test(part))

  function find({ parts, nth }) {
    const top = doc.documentElement, there = [top, ...under(top)], below = of => { const s = new Set(of.flatMap(e => under(e))); return there.filter(e => s.has(e)) }
    let found = [top]
    parts.forEach(({ by, text: t, name: n, exact }, k) => {
      if (by === 'has') found = found.filter(e => has(text(e), t, false))
      else if (by === 'css') { let at = found, out = []; norm(t).split(' ').forEach((part, i) => { out = below(at); if (!i && !k) out = [top, ...out]; out = out.filter(e => fits(e, part)); if (byId(part)) out = real(out); at = out }); found = t.trim() ? out : [] }
      else {
        const none = by === 'role' && t === '' // without a role: the page itself too, and the box of the words in each button
        found = [...none && !k ? [top] : [], ...below(found)].filter(e => by === 'role' ? (role(e) === t || none && tag(e) === 'button') && (n === undefined || has(name(e, there), n, exact)) : by === 'id' ? id(e) === t : by === 'hint' ? e.matches(FIELD) && has(e.placeholder, t, exact)
          : by === 'label' ? (e.matches(FIELD) || /^(input|select|progress|meter|option)$/.test(tag(e))) && name(e, there) !== '' && has(name(e, there), t, exact) : innermost(e, t, exact))
        if (by === 'id') found = real(found)
      }
    })
    const one = nth < 0 ? found.length + nth : nth; return nth === null ? found : found[one] ? [found[one]] : []
  }
  const box = e => { if (!lit(e)) return null; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 ? { x: r.x, y: r.y, w: r.width, h: r.height } : null }

  // ---- the user's acts. The browser's own focus, pointer and :hover stay with the visitor: the page is given a focus and a pointer of its own
  const say = (e, Kind, type, more) => e.dispatchEvent(new win[Kind](type, { bubbles: !/^(focus|blur|mouseenter|mouseleave|pointerenter|pointerleave)$/.test(type), cancelable: !/^(focus|blur|input|change)/.test(type), composed: true, view: Kind === 'Event' || Kind === 'InputEvent' ? undefined : win, ...more }))
  for (const sheet of doc.styleSheets) for (const r of [...sheet.cssRules]) if (/:(hover|active|focus)/.test(r.selectorText ?? '')) sheet.insertRule(r.cssText.replace(/:focus-within/g, ':has([data-focus])').replace(/:focus(-visible)?/g, '[data-focus]').replace(/:hover/g, '[data-over]').replace(/:active/g, '[data-down]'), sheet.cssRules.length)
  function give(e) { // the focus
    if (e === focus) return
    const old = focus; focus = e; all = false; old?.removeAttribute('data-focus'); e?.setAttribute('data-focus', '')
    if (old) { if (old.kept !== undefined && old.kept !== old.value) say(old, 'Event', 'change'); say(old, 'FocusEvent', 'blur', { relatedTarget: e }); say(old, 'FocusEvent', 'focusout', { relatedTarget: e }) }
    if (e) { e.kept = e.matches(FIELD) ? e.value : undefined; say(e, 'FocusEvent', 'focus', { relatedTarget: old }); say(e, 'FocusEvent', 'focusin', { relatedTarget: old }) }
  }
  const its = win.HTMLElement.prototype, { focus: focusing, blur: blurring } = its
  its.focus = function () { if (!this.disabled) give(this) }; its.blur = function () { if (this === focus) give(null) }
  Object.defineProperty(doc, 'activeElement', { configurable: true, get: () => focus?.isConnected ? focus : doc.body })
  const takes = 'input:not([type=hidden]),textarea,select,button,a[href],[tabindex]', path = e => { const p = []; for (; e; e = e.parentElement) p.push(e); return p }
  function move(x, y) {
    const e = doc.elementFromPoint(x, y) ?? doc.body, was = path(over), now = path(e), m = { clientX: x, clientY: y }
    if (e !== over) { for (const p of was) if (!now.includes(p)) { p.removeAttribute('data-over'); say(p, 'MouseEvent', 'mouseleave', m) } if (over) say(over, 'MouseEvent', 'mouseout', m); over = e; say(e, 'MouseEvent', 'mouseover', m); for (const p of now) if (!was.includes(p)) { p.setAttribute('data-over', ''); say(p, 'MouseEvent', 'mouseenter', m) } }
    say(e, 'PointerEvent', 'pointermove', m); say(e, 'MouseEvent', 'mousemove', m); return e
  }
  function pushed(x, y, detail) { const e = move(x, y), m = { clientX: x, clientY: y, detail }; down = e; for (const p of path(e)) p.setAttribute('data-down', ''); say(e, 'PointerEvent', 'pointerdown', m); if (say(e, 'MouseEvent', 'mousedown', m)) give(e.closest(takes)); all = false }
  function let_go(x, y, detail) {
    const e = down, m = { clientX: x, clientY: y, detail }; if (!e) return; for (const p of path(e)) p.removeAttribute('data-down'); down = null
    say(e, 'PointerEvent', 'pointerup', m); say(e, 'MouseEvent', 'mouseup', m)
    // a label gives its click and its focus to what it names (done here: the browser would take the visitor's own focus)
    const named = !e.closest(takes) && e.closest('label')?.control, stay = ev => named && ev.preventDefault(); win.addEventListener('click', stay, { once: true })
    if (!e.closest('button,input,select,textarea')?.disabled) say(e, 'MouseEvent', 'click', m)
    win.removeEventListener('click', stay); if (named && !named.disabled) { give(named); say(named, 'MouseEvent', 'click', m) }
    if (detail === 2) say(e, 'MouseEvent', 'dblclick', m)
  }
  const write = (e, v) => { const p = tag(e) === 'textarea' ? win.HTMLTextAreaElement : win.HTMLInputElement; Object.getOwnPropertyDescriptor(p.prototype, 'value').set.call(e, v) }
  function edit(f, inputType, data) { const e = focus; if (!e?.matches(FIELD) || e.readOnly) return; const v = f(all ? '' : e.value); all = false; if (v === e.value || e.maxLength >= 0 && v.length > e.maxLength) return; write(e, v); say(e, 'InputEvent', 'input', { inputType, data }) }
  function letter(c) { const e = focus ?? doc.body; if (say(e, 'KeyboardEvent', 'keydown', { key: c }) && say(e, 'InputEvent', 'beforeinput', { inputType: 'insertText', data: c })) edit(v => v + c, 'insertText', c); say(focus ?? doc.body, 'KeyboardEvent', 'keyup', { key: c }) }
  function press(chord) { // false: no such key
    const parts = chord === '+' ? ['+'] : chord.split('+'), is = { ctrlKey: false, shiftKey: false, altKey: false, metaKey: false }; let key = null
    for (const p of parts.map(p => p.toLowerCase())) { const m = { ctrl: 'ctrlKey', control: 'ctrlKey', controlormeta: 'ctrlKey', shift: 'shiftKey', alt: 'altKey', meta: 'metaKey', super: 'metaKey', win: 'metaKey' }[p]; if (m) is[m] = true; else { const k = p.replace(/^arrow/, ''); key = KEYS[k] ?? (/^[a-z0-9,\-./`[\]=;]$/.test(k) ? (is.shiftKey ? k.toUpperCase() : k) : /^f([1-9]|1\d|2[0-4])$/.test(k) ? k.toUpperCase() : null) } }
    if (key === null) return false
    const bare = !is.ctrlKey && !is.altKey && !is.metaKey; if (bare && key.length === 1 && key !== ' ') { letter(key); return true }
    const e = focus ?? doc.body, go = say(e, 'KeyboardEvent', 'keydown', { key, ...is }), area = tag(e) === 'textarea', button = e.closest('button,a[href]')
    if (go) {
      if ((is.ctrlKey || is.metaKey) && key === 'a') all = e.matches(FIELD)
      else if (key === 'Backspace') edit(v => v.slice(0, -1), 'deleteContentBackward')
      else if (key === ' ' && e.matches(FIELD)) edit(v => v + ' ', 'insertText', ' ')
      else if (button && (key === 'Enter' || key === ' ' && tag(button) === 'button') || key === ' ' && e.matches('[type=checkbox],[type=radio]')) say(button ?? e, 'MouseEvent', 'click', { detail: 0 })
      else if (key === 'Enter' && area) edit(v => v + '\n', 'insertLineBreak')
      else if (key === 'Enter' && e.form) { const b = [...e.form.elements].find(x => x.type === 'submit'); if (b) b.disabled || say(b, 'MouseEvent', 'click', { detail: 0 }); else e.form.requestSubmit() }
      else if (key === 'Tab') { const t = [...doc.querySelectorAll(takes)].filter(x => box(x) && !x.disabled && x.tabIndex >= 0), i = t.indexOf(e); give(t.at((i + (is.shiftKey ? -1 : 1)) % t.length) ?? null) }
    }
    say(focus ?? doc.body, 'KeyboardEvent', 'keyup', { key, ...is }); return true
  }

  return {
    win, doc, find, box, text, move, pushed, let_go, letter, press,
    value: e => e.matches(FIELD) ? e.value : '', off: e => e.matches('button,input,select,textarea,option') && e.matches(':disabled'), checked: e => e.matches('[type=checkbox],[type=radio]') && e.checked, focused: e => e === focus,
    view: () => ({ w: win.innerWidth, h: win.innerHeight }), scroll: y => doc.scrollingElement.scrollBy({ top: y - win.innerHeight / 2, behavior: 'instant' }),
    pass: ms => win.clock?.pass(ms), get caret() { return focus },
    /** The page given back to the visitor: its own clock, focus and pointer again. */
    free() { win.clock?.free(); Object.assign(its, { focus: focusing, blur: blurring }); delete doc.activeElement; for (const a of ['data-focus', 'data-over', 'data-down']) doc.querySelectorAll(`[${a}]`).forEach(e => e.removeAttribute(a)) },
  }
}
