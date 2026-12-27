// Python's Tk, with ttk in its theme "clam", in a window of macOS 26: a tk.Scale standing beside the page, a ttk.Treeview,
// and in a ttk.Labelframe four coloured tk.Labels (raised, the chosen one sunken), a ttk.Checkbutton, a ttk.Button.
// Every size and colour is read in the picture of the real program: .work/embed/real/tk (lights.py, drawn by the Tk 8.5 of macOS at twice its size).
// The edges of a tk.Label are worked out of its colour, as in TkpGetShadows: 60 % of it, and halfway to white or 140 % of it.
const COLOURS = [['#FFC24D', '#FFFFA6', '#99742E'], ['#F78BB6', '#FFC5FF', '#94536D'], ['#5CC582', '#ADFFC0', '#37764E'], ['#EFF7F2', '#D7DEDA', '#8F9491']]
const OWN = { en: { columns: ['Room', 'Light', 'Colour'], on: 'On' }, fr: { columns: ['Pièce', 'Lumière', 'Couleur'], on: 'Allumée' } }

// The arrows go from line to line, as ttk::treeview::Keynav does.
const arrows = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (/^Arrow(Up|Down)$/.test(e.key)) e.preventDefault(); if (to?.dataset.room) { to.focus(); to.click() } }

export const host = w => {
  const own = OWN[document.documentElement.lang] ?? OWN.en
  return {
    frame: `<div class="lights-tk-bar"><i></i><i></i><i></i><b>${w.app}</b></div>`,
    html: `<div class="lights-tk"><div class="lights-tk-panel">
      <div class="lights-tk-scale"><span aria-hidden="true">${[100, 75, 50, 25, 0].map(n => `<span style="--n:${n}">${n}</span>`).join('')}</span>
        <div class="lights-tk-trough" data-pull="light" data-inset="16" role="slider" aria-orientation="vertical" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><i><b></b></i></div></div>
      <div class="lights-tk-tree lights-tk-edge" role="grid" aria-label="${w.room}">
        <div role="row">${own.columns.map(name => `<span role="columnheader" class="lights-tk-edge">${name}</span>`).join('')}</div>
        ${w.rooms.map((room, i) => `<div role="row" data-room="${i}"><span role="gridcell"><i></i><span>${room}</span></span><span role="gridcell"></span><span role="gridcell"></span></div>`).join('')}
      </div>
      <fieldset class="lights-tk-group"><legend></legend><div class="lights-tk-edge">
        <div class="lights-tk-squares" role="radiogroup" aria-label="${w.colour}">${COLOURS.map(([c, light, dark], i) => `<input type="radio" name="embed-colour" value="${c}" aria-label="${w.colours[i]}" style="--c:${c};--raised:${light};--sunken:${dark}">`).join('')}</div>
        <button type="button" class="lights-tk-check" role="switch" data-run="turn"><i></i><span>${own.on}</span></button>
        <button type="button" class="lights-tk-button lights-tk-edge" data-run="dim"></button>
      </div></fieldset></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-tk' + s), { light, colour } = home.lamps[home.at], tree = $('-tree'), trough = $('-trough')
      tree.onkeydown = arrows
      trough.onpointerdown = () => trough.classList.add('held'); trough.onkeydown = trough.onblur = () => trough.classList.remove('held') // Tk rings a scale for the keyboard only
      tree.querySelectorAll('[data-room]').forEach((line, i) => {
        const { light, colour } = home.lamps[i], [name, level, tint] = line.children
        line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1
        name.firstChild.style.background = colour; level.textContent = light ? light + w.percent : w.off; tint.textContent = w.colours[COLOURS.findIndex(c => c[0] === colour)] ?? ''
      })
      trough.style.setProperty('--at', light); trough.ariaValueNow = light; trough.querySelector('b').textContent = light
      $('-group legend').textContent = w.rooms[home.at]; $('-check').ariaChecked = light > 0; $('-button').textContent = w.less(home.by)
      box.querySelectorAll('.lights-tk-squares input').forEach(input => { input.checked = input.value === colour })
    },
  }
}
