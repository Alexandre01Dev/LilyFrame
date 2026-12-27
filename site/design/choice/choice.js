// One choice among a few words. The HTML already marks the chosen option: without this script the page shows the right state.
const STEP = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }
const calls = new WeakMap // each choice and whom it tells: called again, the function changes the listener instead of adding one

/** `root` is the `.choice`: role="radiogroup", its options role="radio" with `data-v`; an option that is not there yet is `disabled`.
 *  A gesture that changes the value calls `change(v)`, then sends `choose` (it bubbles, `detail` is the value). Setting `value` here tells nobody. */
export function choice(root, change, value) {
  const open = () => [...root.querySelectorAll('[role=radio]:not(:disabled)')], on = b => b.getAttribute('aria-checked') === 'true'
  const mark = chosen => { for (const b of root.querySelectorAll('[role=radio]')) { b.setAttribute('aria-checked', b === chosen); b.tabIndex = b === chosen ? 0 : -1 } }
  const l = open(); mark(l.find(b => b.dataset.v === value) ?? l.find(on) ?? l[0])
  const again = calls.has(root); if (change || !again) calls.set(root, change); if (again) return
  const pick = b => { if (!b || b.disabled || on(b)) return; mark(b); const v = b.dataset.v; calls.get(root)?.(v); root.dispatchEvent(new CustomEvent('choose', { bubbles: true, detail: v })) }
  root.addEventListener('click', e => pick(e.target.closest('[role=radio]')))
  root.addEventListener('keydown', e => {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const l = open(), i = l.indexOf(e.target.closest('[role=radio]')), b = i < 0 ? null : e.key === 'Home' ? l[0] : e.key === 'End' ? l.at(-1) : STEP[e.key] ? l[(i + STEP[e.key] + l.length) % l.length] : null
    if (b) { e.preventDefault(); b.focus(); pick(b) }
  })
}
