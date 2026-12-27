// The lines follow the choice above them. The numbers are in the HTML: `data-<what>` on the group is its scale, on a line its value.
const WORDS = { fr: { unit: '\u00a0Mo', none: 'Pas mesuré', colon: '\u00a0: ' }, en: { unit: '\u00a0MB', none: 'Not measured', colon: ': ' } }
const amount = (v, lang, digits = 1) => (+v).toLocaleString(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits }) + WORDS[lang].unit

/** `root` holds a choice, the `.compare` group and an `aria-live` line. Listens to `choose`; a value the group has no scale for is ignored. */
export function compare(root) {
  const group = root.querySelector('.compare'), aloud = root.querySelector('[aria-live]'), top = group.querySelector('.scale>b')
  const lines = [...group.querySelectorAll('li:not(.scale)')], both = (e, words) => { e.innerHTML = Object.keys(WORDS).map(l => `<span lang="${l}">${words(l)}</span>`).join('') }
  const read = (e, lang) => (e.querySelector(`[lang=${lang}]`) ?? e).textContent
  root.addEventListener('choose', ({ detail: what }) => {
    const max = group.dataset[what]; if (!max) return
    group.style.setProperty('--max', max); both(top, l => amount(max, l, 0))
    for (const e of lines) {
      if (e.classList.contains('soon')) continue
      const v = e.dataset[what]; e.classList.toggle('absent', !v); e.style.setProperty('--v', v ?? 0)
      both(e.querySelector('b'), l => v ? amount(v, l) : WORDS[l].none)
    }
    const name = e => e.querySelector('.name').firstChild.textContent, said = root.querySelector(`[data-v=${what}]`)
    both(aloud, l => read(said, l) + WORDS[l].colon + lines.map(e => { const w = read(e.querySelector('b'), l); return name(e) + ' ' + (e.classList.contains('absent') ? w.toLowerCase() : w) }).join(', ') + '.')
  })
}
