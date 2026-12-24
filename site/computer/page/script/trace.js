// What a script does to its page, told as it does it, with the line that does it. The script is not touched: the page's own functions
// are wrapped before it runs, and each call reads its line in the stack. The same for a frame's window and for the engine's worker.
/** A line of the script in a stack: by the name it was given, or as Firefox calls a script put in a page or read by eval. */
export const LINE = /(?:order\.js|> (?:injectedScript|eval)):(\d+)/
const CHANGES = 'setAttribute removeAttribute toggleAttribute append prepend before after remove replaceWith replaceChildren insertAdjacentHTML insertAdjacentElement insertAdjacentText innerHTML outerHTML className id animate textContent nodeValue appendChild insertBefore removeChild replaceChild innerText hidden title disabled'

/** `tell({ line, what, element, type })` at each call; `what`: 'listen', 'change' or 'outside' (the network, the storage). Answers
 *  `answers(target, type)`: the line of the listener that will hear this event first, or 0. */
export function trace(window, tell) {
  const { HTMLElement, HTMLButtonElement, SVGElement, EventTarget, DOMTokenList, Storage, Response } = window, heard = new WeakMap(), owners = new WeakMap()
  const line = () => +(LINE.exec(new Error().stack)?.[1] ?? 0)
  let inside = 0                                                    // (a function may use another one of these: only the first is told)

  /** What `act` does is told once it is done. */
  const told = (act, what, owner = (target) => target) => function (...given) {
    let back
    inside++
    try { back = act.apply(this, given) } finally { inside-- }
    const at = !inside && line()
    if (at) tell({ line: at, what, element: owner(this) })
    return back
  }
  /** The functions and properties of these names, wherever they are from a prototype up. */
  const wrap = (from, names, what, owner) => {
    for (let on = from?.prototype; on && on !== window.Object.prototype && on !== Object.prototype; on = Object.getPrototypeOf(on)) for (const name of names.split(' ')) {
      const own = Object.getOwnPropertyDescriptor(on, name), key = own?.set ? 'set' : 'value'
      if (typeof own?.[key] === 'function' && own.configurable && !own[key].told) { own[key] = told(own[key], what, owner); own[key].told = true; Object.defineProperty(on, name, own) }
    }
  }
  const element = (node) => (node.nodeType === 1 ? node : node.parentElement), nobody = () => null
  for (const from of [HTMLElement, HTMLButtonElement, SVGElement]) wrap(from, CHANGES, 'change', element)
  wrap(DOMTokenList, 'add remove toggle replace', 'change', (list) => owners.get(list))
  wrap(Storage, 'setItem getItem removeItem', 'outside', nobody)
  wrap(Response, 'json text', 'outside', nobody)
  if (window.fetch) window.fetch = told(window.fetch.bind(window), 'outside', nobody)

  // An element's list of classes says whose it is; its style and its data are given through a stand-in that says what is written in it.
  const given = (name, make) => {
    for (const from of [HTMLElement, SVGElement]) for (let on = from?.prototype; on; on = Object.getPrototypeOf(on)) {
      const own = Object.getOwnPropertyDescriptor(on, name)
      if (own?.get && own.configurable && !own.get.told) { const { get } = own; own.get = function () { return make(get.call(this), this) }; own.get.told = true; Object.defineProperty(on, name, own) }
    }
  }
  const written = (real, element) => new Proxy(real, {
    get: (_, key) => { const value = real[key]; return typeof value !== 'function' ? value : told((...with_) => value.apply(real, with_), /^(set|remove)/.test(String(key)) ? 'change' : 'read', () => element) },
    set: (_, key, value) => { told(() => { real[key] = value }, 'change', () => element)(); return true },
  })
  given('classList', (list, element) => { owners.set(list, element); return list })
  given('style', written); given('dataset', written)

  // Who listens, and from which line.
  const listens = (target, type) => { const at = line(), all = heard.get(target) || {}; if (!at) return; (all[type] ||= []).push(at); heard.set(target, all); tell({ line: at, what: 'listen', element: target.nodeType === 1 ? target : null, type }) }
  const { addEventListener } = EventTarget.prototype
  EventTarget.prototype.addEventListener = function (type, ...how) { listens(this ?? window, String(type)); return addEventListener.call(this ?? window, type, ...how) }
  for (let on = HTMLElement.prototype; on; on = Object.getPrototypeOf(on)) {
    const own = Object.getOwnPropertyDescriptor(on, 'onclick')
    if (own?.set) { const { set } = own; Object.defineProperty(on, 'onclick', { ...own, set(listener) { listens(this, 'click'); set.call(this, listener) } }) }
  }

  return (target, type) => {
    for (let at = target; at; at = at.parentNode) if (heard.get(at)?.[type]) return heard.get(at)[type][0]
    return heard.get(window)?.[type]?.[0] ?? 0
  }
}
