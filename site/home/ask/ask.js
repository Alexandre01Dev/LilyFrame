// The small card low on the home page: « Want to see the technical demo? ». It comes a few seconds after the page is there. It never stands on a button: while something one can
// press is under it, it waits below the window. Closed once, by its button or by Escape, it does not come back: that is kept in the visitor's own browser.
const KEPT = 'lilyframe-demo-closed', AFTER = 4000
const WORDS = {
  en: { ask: 'Want to see the technical demo?', go: 'See the demo', close: 'Close' },
  fr: { ask: 'Voulez-vous voir la démo technique ?', go: 'Voir la démo', close: 'Fermer' },
}
const closed = () => { try { return !!localStorage.getItem(KEPT) } catch { return false } }

export function ask(after, { lang = 'en' } = {}) {
  if (closed()) return
  const t = WORDS[lang] ?? WORDS.en, card = document.createElement('aside')
  card.className = 'demo-ask'; card.setAttribute('aria-label', t.go); card.inert = true
  // (the sentence is written when the card comes: a screen reader says it then, once it has finished what it was saying)
  card.innerHTML = `<p role="status"></p><a href="../demo/?lang=${lang}">${t.go}</a><button type="button" aria-label="${t.close}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3.500 3.500 9 9M12.500 3.500l-9 9"/></svg></button>`
  after.after(card)
  let ready = false, came = null, timer = 0
  // (a panel or the menu of the bar, or one of the first screen's devices brought near: Escape is for them)
  const busy = () => document.querySelector('header [aria-expanded=true]') || document.documentElement.style.overflow === 'hidden' || document.querySelectorAll('#pond button[data-aside]').length > 1
  const PRESS = 'main :is(a,button,input,select,textarea,summary,[role=radio],[role=slider],[role=button])'
  /** Is something that one can press where the card stands? */
  const taken = () => {
    const r = card.getBoundingClientRect(), high = r.height, bottom = innerHeight - (parseFloat(getComputedStyle(card).bottom) || 0), top = bottom - high
    for (const e of document.querySelectorAll(PRESS)) { if (card.contains(e)) continue; const b = e.getBoundingClientRect(); if (b.width && b.bottom > top - 6 && b.top < bottom + 6 && b.right > r.left - 6 && b.left < r.right + 6 && getComputedStyle(e).visibility !== 'hidden') return true }
    return false
  }
  const look = () => { if (!ready || !card.isConnected) return; const here = card.contains(document.activeElement) || (!busy() && !taken()); if (here === card.classList.contains('here')) return; card.classList.toggle('here', here); card.inert = !here; if (here) card.firstChild.textContent ||= t.ask }
  // while the page moves the card leaves as soon as it would touch something; it comes back once the page is still
  const moved = () => { clearTimeout(timer); timer = setTimeout(look, 260); if (card.classList.contains('here') && !card.contains(document.activeElement) && (busy() || taken())) { card.classList.remove('here'); card.inert = true } }
  const close = () => { try { localStorage.setItem(KEPT, '1') } catch {} const back = card.contains(document.activeElement); card.classList.remove('here'); card.inert = true; removeEventListener('scroll', moved); removeEventListener('resize', moved); removeEventListener('keydown', key); clearInterval(watch); if (back) for (const e of [came, ...[...after.querySelectorAll('[data-words] a')].reverse()]) { e?.focus({ preventScroll: true }); if (e && document.activeElement === e) break } setTimeout(() => card.remove(), 700) }
  const key = e => { if (e.key === 'Escape' && !e.defaultPrevented && card.classList.contains('here') && !busy()) close() }
  card.querySelector('button').addEventListener('click', close); card.querySelector('a').addEventListener('click', () => { try { localStorage.setItem(KEPT, '1') } catch {} })
  card.addEventListener('focusin', e => { if (!card.contains(e.relatedTarget)) came = e.relatedTarget })
  addEventListener('scroll', moved, { passive: true }); addEventListener('resize', moved); addEventListener('keydown', key)
  const watch = setInterval(look, 1500) // (the first screen changes by itself, and sections arrive)
  setTimeout(() => { ready = true; look() }, AFTER)
}
