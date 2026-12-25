// Java's Swing in Metal, its own look, with the frame it draws itself: a JTable (a JProgressBar and a JCheckBox in its cells), and in a TitledBorder
// a JSlider with its ticks, a JSpinner, four JToggleButtons, a JCheckBox, a JButton.
// Every size and colour is read in the picture of the real program: .work/embed/real/swing (Lights.java, drawn by Java 27 at twice its size).
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2']
const OWN = {
  en: { columns: ['Room', 'Light', 'Colour', 'On'], light: 'Light:', colour: 'Colour:', on: 'On' },
  fr: { columns: ['Pièce', 'Lumière', 'Couleur', 'Allumée'], light: 'Lumière\u00a0:', colour: 'Couleur\u00a0:', on: 'Allumée' },
}
const RULER = Array.from({ length: 21 }, (_, i) => `<i style="--n:${i * 5}"></i>`).join('') + [0, 25, 50, 75, 100].map(n => `<span style="--n:${n}">${n}</span>`).join('')

// The spinner has no wire of its own to the section: it presses the keys of the slider.
const press = (slider, key, times = 1) => { while (times-- > 0) slider.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })) }
const reach = (slider, to) => { const by = to - slider.ariaValueNow, way = by > 0 ? 'Up' : 'Down'; press(slider, 'Page' + way, Math.abs(by) / 10 | 0); press(slider, 'Arrow' + way, Math.abs(by) % 10) }

// What this window does by itself, and the section does not have to know.
function live(box) {
  const $ = s => box.querySelector('.lights-swing' + s), table = $('-table'), slider = $('-slider'), field = $('-spinner input')
  // The arrows go from line to line. The cell one has pressed has the thin blue line; its check box turns the light of its room.
  table.onkeydown = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (/^Arrow(Up|Down)$/.test(e.key)) e.preventDefault(); if (to?.dataset.room) { to.focus(); to.click() } }
  table.onpointerdown = e => { const cell = e.target.closest('[role=gridcell]'); if (cell) table.dataset.lead = [...cell.parentNode.children].indexOf(cell) }
  table.onclick = e => { if (e.detail && e.target.closest('[role=gridcell]:last-child')) setTimeout(() => $('-on').click()) }
  field.onchange = () => { const to = parseInt(field.value, 10); if (to >= 0 && to <= 100) reach(slider, to); field.value = slider.ariaValueNow }
  field.onkeydown = e => { if (/^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); press(slider, e.key) } }
  // Held, an arrow of the spinner goes on: after 300 ms, then every 60, as in BasicSpinnerUI.
  let held; const stop = () => clearTimeout(held), again = (key, wait) => { press(slider, key); held = setTimeout(again, wait, key, 60) }
  box.querySelectorAll('.lights-swing-spinner button').forEach((button, i) => { button.onpointerdown = e => { if (!e.button) { stop(); again(i ? 'ArrowDown' : 'ArrowUp', 300) } }; button.onpointerup = button.onpointerleave = button.onpointercancel = stop })
}

export const host = w => {
  const own = OWN[document.documentElement.lang] ?? OWN.en
  return {
    frame: `<div class="lights-swing-bar"><i class="lights-swing-frame"></i><i class="lights-swing-icon"></i><b>${w.app}</b><i class="lights-swing-bumps"></i><span aria-hidden="true"><i></i><i></i><i></i></span></div>`,
    html: `<div class="lights-swing"><div class="lights-swing-panel">
      <div class="lights-swing-table" role="grid" aria-label="${w.room}">
        <div role="row">${own.columns.map(name => `<span role="columnheader">${name}</span>`).join('')}</div>
        ${w.rooms.map((room, i) => `<div role="row" data-room="${i}"><span role="gridcell">${room}</span><span role="gridcell"><b></b></span><span role="gridcell"><i class="lights-swing-chip"></i><span></span></span><span role="gridcell"><i class="lights-swing-check" aria-hidden="true"></i></span></div>`).join('')}
      </div>
      <fieldset class="lights-swing-group"><legend></legend><div>
        <span>${own.light}</span>
        <div class="lights-swing-slider" data-pull="light" data-inset="12" role="slider" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><b></b><span aria-hidden="true">${RULER}</span><i></i></div>
        <span class="lights-swing-spinner"><input inputmode="numeric" autocomplete="off" aria-label="${w.light}"><button type="button" tabindex="-1" aria-hidden="true"></button><button type="button" tabindex="-1" aria-hidden="true"></button></span>
        <span>${own.colour}</span>
        <div class="lights-swing-choices" role="radiogroup" aria-label="${w.colour}">${COLOURS.map((c, i) => `<label data-tip="${w.colours[i]}"><input type="radio" name="embed-colour" value="${c}" aria-label="${w.colours[i]}"><span><i class="lights-swing-chip" style="--c:${c}"></i></span></label>`).join('')}</div>
        <button type="button" class="lights-swing-on" role="switch" data-run="turn"><i class="lights-swing-check"></i><span>${own.on}</span></button>
        <button type="button" class="lights-swing-button" data-run="dim"><span></span></button>
      </div></fieldset></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-swing' + s), { light, colour } = home.lamps[home.at], slider = $('-slider'), field = $('-spinner input'), table = $('-table')
      if (!table.onclick) live(box)
      table.querySelectorAll('[data-room]').forEach((line, i) => {
        const { light, colour } = home.lamps[i], [, bar, name, check] = line.children
        line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1; line.style.setProperty('--at', light); line.style.setProperty('--c', colour)
        bar.firstChild.textContent = light + w.percent; name.lastChild.textContent = w.colours[COLOURS.indexOf(colour)] ?? ''; check.firstChild.classList.toggle('on', light > 0)
      })
      $('-group legend').textContent = w.rooms[home.at]
      slider.style.setProperty('--at', light); slider.ariaValueNow = light
      if (field.dataset.light !== '' + light) field.value = field.dataset.light = light
      $('-on').ariaChecked = light > 0; $('-button').firstChild.textContent = w.less(home.by)
      box.querySelectorAll('.lights-swing-choices input').forEach(input => { input.checked = input.value === colour })
    },
  }
}
