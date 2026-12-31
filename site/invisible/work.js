// The kinds of work, one at a time: a window in the dark that does it, the sheet where the result lands, and the cases beside it.
//   work(root, { lang, calm, words }) → { resume(), pause(), over: each kind has been told, or the one that was chosen, and nothing moves }
import { choice } from '../design/choice/choice.js'
import { clock, pane, fly } from './pane.js'
import { jobs } from './jobs.js'

export function work(root, { lang, calm, words: w }) {
  // (on a phone the next one does not come by itself: the page under it would move)
  const small = matchMedia('(max-width:900px)'), list = jobs(lang), time = clock(calm); let now = 0, mine = calm, over = false, begun = false, run = 0, told = 0, still = false
  root.innerHTML = `<h2>${w.title}</h2><div class="choice" role="radiogroup" aria-label="${w.which}">${list.map(j => `<button type="button" role="radio" data-v="${j.id}">${j.name}</button>`).join('')}</div>
  <div class="bench" aria-hidden="true"><div class="room"><i class="ghost a"><b></b><b></b><b></b></i><i class="ghost b"><b></b><b></b></i><div class="big"></div></div><div class="tray"><h3></h3><ul></ul></div></div><ul class="cases"></ul><p class="note">${w.note}</p>`
  const $ = q => root.querySelector(q), bench = $('.bench'), tray = $('.tray'), ul = $('.tray ul'), cases = $('.cases'), group = $('.choice'), p = pane($('.big'), {}, time).away()
  const line = (label, value, mark) => { const li = document.createElement('li'); if (mark) li.className = mark; li.innerHTML = `<span>${label}</span><b>${value}</b>`; return li }
  const t = {
    /** What was read flies to its line. `said`: other words than those of the page. */
    async add(from, label, value = '', mark = '', said) { const li = line(label, value, mark); li.classList.add('new'); const free = ul.querySelector('.free'); free ? free.replaceWith(li) : ul.append(li); if (said !== '') await fly(time, bench, from, li, said ?? from.textContent); li.classList.remove('new'); await time.wait(260) },
    set(label, value) { ul.append(line(label, value, 'todo')) }, look(i) { [...ul.children].forEach((li, k) => li.classList.toggle('now', k === i)) }, tick(i) { ul.children[i].className = 'ok' },
    photo(html, kind) { const li = document.createElement('li'); li.className = 'photo ' + kind; li.innerHTML = html; ul.append(li) },
    talk(words, who = 'ai') { const li = document.createElement('li'); li.className = 'talk ' + who; li.textContent = words; ul.append(li) },
  }
  const say = () => { const j = list[now]; cases.innerHTML = j.cases.map(([s, today]) => `<li><p>${s}</p><small class="${today ? 'today' : 'soon'}">${today ? w.today : w.soon}</small></li>`).join('') }
  async function play() {
    time.drop(); const me = ++run, j = list[now]; begun = true; still = false; bench.querySelectorAll('.pane-fly').forEach(e => e.remove()); p.away(); tray.className = 'tray off'; await time.wait(320)
    p.show(j); p.page.classList.remove('more'); tray.className = `tray${j.shelf ? ' shelf' : ''}${j.talk ? ' chat' : ''}`; $('.tray h3').textContent = j.head; ul.innerHTML = '<li class="free"><i></i><i></i></li>'.repeat(j.lines ?? 0); await j.run(p, t); if (me !== run) return; still = true; told++
    if (mine || small.matches) return; do await time.wait(5200); while (over || group.contains(document.activeElement)); if (mine || me !== run) return; now = (now + 1) % list.length; choice(group, pick, list[now].id); say(); play()
  }
  const pick = v => { mine = true; now = list.findIndex(j => j.id === v); say(); play() }
  choice(group, pick, list[0].id); say(); root.addEventListener('pointerenter', e => { over = e.pointerType === 'mouse' }); root.addEventListener('pointerleave', () => { over = false })
  return { resume() { time.hold(false); if (!begun) play() }, pause() { time.hold(true) }, get over() { return still && (mine || small.matches || told >= list.length) } }
}
