// "A page in your own program": one window and the files under it, on two sides. The lamp is a page. On the first side the rest of the window is in Froglet
// too (own.js); on the second it is a program written in another language (others.js). A switch goes from one to the other, and the lamp stays as it is.
//   embed(root, { lang }) fills the empty section `root` and gives { pause, resume, turn }.
import { WORDS } from './words.js'
import { own } from './own.js'
import { others } from './others.js'
import { PROGRAMS } from './programs.js'

export async function embed(root, { lang }) {
  const w = WORDS[lang], still = matchMedia('(prefers-reduced-motion:reduce)'), names = ['own', 'others']
  root.innerHTML = `<div class="embed" data-side="own"><h2 class="embed-title">${w.title}</h2><p class="embed-lead">${w.lead}</p>
    <div class="embed-choice"><div class="embed-switch" role="radiogroup" aria-label="${w.sides}">${names.map((name, i) => `<label><input type="radio" id="embed-side-${name}" name="embed-side" value="${name}"${i ? '' : ' checked'}><span>${w[name]}</span></label>`).join('')}</div>
      <label class="embed-with" for="embed-side-others">${PROGRAMS.map((p, i) => `<span data-program="${i}">${i ? p.name : w.and}</span>`).join(', ')}</label></div>
    <div class="embed-sides"><div class="embed-own"></div><div class="embed-others" inert></div></div></div>`
  const $ = s => root.querySelector(s), box = $('.embed'), bar = $('.embed-switch'), panes = names.map(name => $('.embed-' + name))
  // The switch and the wires have the colour of the lamp in view.
  const shade = i => colour => { if (box.dataset.side === names[i]) box.style.setProperty('--lamp', colour) }
  const place = () => { const { offsetLeft, offsetWidth } = bar.querySelector('label:has(:checked)'); bar.style.setProperty('--at', offsetLeft + 'px'); bar.style.setProperty('--wide', offsetWidth + 'px') }
  new ResizeObserver(place).observe(bar)

  // The side that comes is laid over the window of the one that leaves: the lamp, the same on both, does not move, and what is around it changes.
  let sides, coming
  function turn(name) {
    bar.querySelector(`[value=${name}]`).checked = true; place()
    if (!sides || box.dataset.side === name) return // pressed before the sides are there: it is done when they come
    const to = names.indexOf(name), from = 1 - to
    coming?.finish(); box.dataset.side = name; sides[to].give(sides[from].take())
    panes[to].inert = false; panes[from].inert = true; panes[from].classList.add('leaves')
    coming = panes[to].animate([{ opacity: 0 }, { opacity: 1 }], { duration: still.matches ? 0 : 260, easing: 'ease-out' }); coming.onfinish = () => panes[from].classList.remove('leaves')
  }
  bar.addEventListener('change', e => turn(e.target.value))
  // From the first side, a name goes to the second one with its program.
  $('.embed-with').addEventListener('click', e => { if (e.target.dataset.program) $(`[name=embed-name][value="${e.target.dataset.program}"]`)?.click() })
  sides = await Promise.all([own(panes[0], { lang, w, still, shade: shade(0) }), others(panes[1], { lang, w, still, shade: shade(1) })])
  if (sides[0].alone) $('.embed-choice').hidden = true; else turn(bar.querySelector(':checked').value)
  return { pause: () => sides.forEach(side => side.pause()), resume() {}, turn }
}
