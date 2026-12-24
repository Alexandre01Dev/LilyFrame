// For Rust and Node: macOS's Terminal with the program running in it, and beside it the picture that the program writes, open in a viewer.
// The program is real, in both languages (.work/embed/real/terminal): what stands here is its screen, character for character, and it has its keys.
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2'], CELL = 7, ROW = 15
const OWN = { en: ['↑↓ room', '←→ light', by => `d dim by ${by}`, 'space switch', 'c colour'], fr: ['↑↓ pièce', '←→ lumière', by => `d baisser de ${by}`, 'espace allumer', 'c couleur'] }
// What cargo says before it starts a program that has changed.
const CARGO = [['Compiling', 'lights v0.1.0 (/Users/nour/lights)'], ['Finished', '`dev` profile [unoptimized + debuginfo] target(s) in 0.61s'], ['Running', '`target/debug/lights`']]
// Plain shapes of ours: a side bar, a glass that takes away and one that adds, a letter, a glass.
const glass = more => `<svg viewBox="0 0 20 20"><circle cx="8.5" cy="8.5" r="6"/><path d="M13 13l4.6 4.6${more}"/></svg>`
const TOOLS = [`<svg viewBox="0 0 20 20"><rect x="1" y="3.5" width="18" height="13" rx="2.5"/><path d="M7 3.5v13"/></svg><svg viewBox="0 0 8 20"><path d="M1 9l3 3 3-3"/></svg>`, glass('M6 8.5h5') + glass('M6 8.5h5M8.5 6v5'), '<b>i</b>', glass('')].map(shapes => `<span>${shapes}</span>`)

export const host = w => {
  const own = OWN[document.documentElement.lang] ?? OWN.en, press = (run, text) => `<button type="button" data-run="${run}">${text}</button>`
  return {
    frame: `<div class="lights-terminal-viewer"><i></i><i></i><i></i>${TOOLS[0]}<b></b><span aria-hidden="true">${TOOLS.slice(1).join('')}</span></div>`,
    html: `<div class="lights-terminal"><div class="lights-terminal-bar"><i></i><i></i><i></i><svg viewBox="0 0 16 13" aria-hidden="true"><path fill="#3F9BD0" d="M0 2.2C0 1 .8.4 1.9.4h3.6l1.7 1.5h7C15.3 1.9 16 2.6 16 3.7v2H0z"/><path fill="#6CC6F2" d="M0 4.3h16v6.5c0 1.2-.7 1.8-1.8 1.8H1.8C.7 12.6 0 12 0 10.8z"/></svg><b></b></div>
      <div class="lights-terminal-screen"><div>
        <p>Last login: Thu Dec 24 09:58:12 on ttys001</p><p class="lights-terminal-run"></p><div class="lights-terminal-cargo">${CARGO.map(([verb, rest]) => `<p><b>${verb.padStart(12)}</b> ${rest}</p>`).join('')}</div><p> </p>
        <div class="lights-terminal-rooms" role="radiogroup" aria-label="${w.room}">${w.rooms.map((room, i) => `<div data-room="${i}"><span role="radio"><b></b><span>${room.padEnd(13)}</span></span><span><i></i><i></i></span><span></span></div>`).join('')}</div><p> </p>
        <p class="lights-terminal-keys">${own[0]}  ${own[1]}  ${press('dim', '')}  ${press('turn', own[3])}  ${own[4]} <span role="radiogroup" aria-label="${w.colour}">${COLOURS.map((c, i) => `<input type="radio" name="embed-colour" value="${c}" style="color:${c}" aria-label="${w.colours[i]}">`).join(' ')}</span></p><p> </p>
        <p class="lights-terminal-said"></p></div></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-terminal-' + s), screen = $('screen'), { program: { run, picture }, lamps, at } = home, rust = run.startsWith('cargo')
      // A press in the picture brings its window in front; the Terminal comes back as soon as one leaves it.
      const inside = box.querySelector('iframe').contentWindow, behind = on => () => box.classList.toggle('lights-terminal-behind', on); inside.onfocus = behind(true); inside.onblur = behind(false)
      box.classList.toggle('lights-terminal-stacked', $('bar').parentNode.parentNode.offsetTop > box.querySelector('iframe').offsetTop)
      const columns = Math.floor((screen.clientWidth - 20) / CELL), rows = Math.floor((screen.clientHeight - 17) / ROW), wide = Math.max(10, Math.min(40, columns - 20))
      $('viewer>b').textContent = picture
      $('bar b').textContent = `lights — ${rust ? 'lights' : run} — ${columns}×${rows}`; screen.style.paddingBottom = screen.clientHeight - 10 - rows * ROW + 'px' // whole lines only, also when they go up
      $('run').textContent = `nour@MacBook-Air lights % ${run}`; $('cargo').hidden = !rust
      ;[...$('rooms').children].forEach((line, i) => {
        const [name, bar, figure] = line.children, { light, colour } = lamps[i], here = i === at, lit = Math.round(light * wide / 100)
        line.style.setProperty('--c', colour); name.ariaChecked = here; name.tabIndex = here ? 0 : -1; name.firstChild.textContent = here ? '❯ ' : '  '
        bar.firstChild.textContent = '━'.repeat(lit); bar.lastChild.textContent = '─'.repeat(wide - lit); figure.textContent = String(light).padStart(4)
        const slider = { role: 'slider', tabindex: 0, 'data-pull': 'light', 'aria-label': w.light, 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': light }
        for (const key in slider) here ? bar.setAttribute(key, slider[key]) : bar.removeAttribute(key)
      })
      $('keys [data-run=dim]').textContent = own[2](home.by)
      box.querySelectorAll('.lights-terminal-keys input').forEach(input => { input.checked = input.value === lamps[at].colour })
      $('said').textContent = home.said.slice(-5).join('\n')
      screen.onkeydown = e => keys(e, screen, lamps[at].colour)
      // A window that changes its width has other columns.
      screen.again = () => this.show(box, home); if (!screen.seen) (screen.seen = new ResizeObserver(() => screen.isConnected ? screen.again() : screen.seen.disconnect())).observe(screen, { box: 'border-box' })
    },
  }
}
// The keys of the program answer wherever one is in its window.
function keys(e, screen, colour) {
  if (e.metaKey || e.ctrlKey || e.altKey || e.key.startsWith('Arrow') && e.target.matches('input')) return // (four radios have their own arrows)
  const bar = screen.querySelector('[data-pull]'), line = bar.parentNode, on = bar.contains(e.target), press = node => { e.preventDefault(); node?.click() }
  if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { const to = e.key === 'ArrowUp' ? line.previousElementSibling : line.nextElementSibling; press(to); (to ?? line).children[on ? 1 : 0].focus() }
  else if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !on) { e.preventDefault(); bar.dispatchEvent(new KeyboardEvent('keydown', { key: e.key, bubbles: true, cancelable: true })) }
  else if (e.key === 'd') press(screen.querySelector('[data-run=dim]'))
  else if (e.key === 'c') press(screen.querySelectorAll('input')[(COLOURS.indexOf(colour) + 1) % 4])
  else if (e.key === ' ' && !e.target.matches('button,input')) press(screen.querySelector('[data-run=turn]'))
}
