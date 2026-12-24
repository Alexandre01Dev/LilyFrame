// Godot 4.8's editor, in its own theme, in a window of macOS. Over the page, the tab of the scene that runs and the bar of the Game workspace; beside it the
// Scene dock, where a room is a light, and the Inspector, with what room.gd exports: a range, a Color, a bool, a tool button.
// Sizes and colours are those of the theme's source and of the pictures its makers publish (.work/embed/engines), at 12/14 of their size.
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2']

// Plain shapes of ours, in sixteenths: `line` is drawn with a stroke, `full` is filled.
const line = (d, width = 2) => `<path fill="none" stroke="currentColor" stroke-width="${width}" d="${d}"/>`, full = d => `<path fill-rule="evenodd" d="${d}"/>`, dot = (x, y, r) => `<circle cx="${x}" cy="${y}" r="${r}"/>`
const ring = (r = 5, width = 2, more = '') => `<circle cx="8" cy="8" r="${r}" fill="none" stroke="currentColor" stroke-width="${width}"${more}/>`, tint = (colour, d) => `<path fill="${colour}" d="${d}"/>`
const SHAPES = {
  plus: line('M8 2v12M2 8h12'), cross: line('M3.5 3.5l9 9M12.5 3.5l-9 9'), down: line('M4 6l4 4 4-4'), left: line('M10.5 3l-5 5 5 5'), right: line('M5.5 3l5 5-5 5'), dots: dot(8, 3, 1.7) + dot(8, 8, 1.7) + dot(8, 13, 1.7),
  link: line('M6.3 9.7l3.4-3.4M7.2 5l1.6-1.6a2.7 2.7 0 0 1 3.8 3.8L11 8.8M8.8 11l-1.6 1.6a2.7 2.7 0 0 1-3.8-3.8L5 7.2'), find: line('M10 6.5a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0M9 9l5 5'), tools: line('M4.5 1.5v6M11.5 7v7.5', 1.6) + line('M4.5 9v5.5', 3.4) + line('M9 2v2.4a2.5 2.5 0 0 0 5 0V2'),
  sheet: full('M6 1h7.6A1.4 1.4 0 0 1 15 2.4V5h-3.4v7a3 3 0 0 1-3 3H2.4A1.4 1.4 0 0 1 1 13.6V11h3V3a2 2 0 0 1 2-2z'), gear: ring(3.3, 2.6) + ring(5.8, 2.6, ' stroke-dasharray="2.28 2.28"'), ring: ring(),
  bulb: full('M8 1a5 5 0 0 0-2.6 9.3V12h5.2v-1.7A5 5 0 0 0 8 1zm0 2.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5zM6 13.2h4V15H6z'), eye: full('M8 3C4.7 3 2 4.9.6 8 2 11.1 4.7 13 8 13s6-1.9 7.4-5C14 4.9 11.3 3 8 3zm0 1.7a3.3 3.3 0 1 1 0 6.6 3.3 3.3 0 0 1 0-6.6zm0 1.6a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z'), shut: line('M1.5 7q6.5 5.5 13 0') + line('M3.8 9.2l-1.2 1.8M8 10.3v2.4M12.2 9.2l1.2 1.8', 1.6),
  flat: line('M4 11.5V4h7.5') + full('M1.3 10.5h5.4L4 14.5zM10.5 1.3v5.4L14.5 4z'), space: line('M4 5v7h7M4.5 11.5l6-6') + full('M1.6 5.5h4.8L4 1.8zM10.5 9.6v4.8L14.2 12zM8.6 3h4.9v4.9z'), stick: full('M2 11h12v3.5H2zM7 6h2v6H7z') + dot(8, 4.2, 3), store: line('M2 9v5h12V9M8 1.5V8') + full('M4.3 6h7.4L8 10.5z'),
  again: line('M3.3 6.2A5 5 0 1 1 3.8 11') + full('M2 2v5.6h5.6z'), play: full('M4 2.5v11l9-5.5z'), pause: full('M3 2.5h3.8v11H3zM9.2 2.5H13v11H9.2z'), stop: full('M3 3h10v10H3z'), reel: full('M8 1.5a6 6 0 1 0 3 11.2V14.5h3.5V13H13A6 6 0 0 0 8 1.5zm0 1.6a1.3 1.3 0 1 1 0 2.6 1.3 1.3 0 0 1 0-2.6zM4.7 6.2a1.3 1.3 0 1 1 0 2.6 1.3 1.3 0 0 1 0-2.6zm6.6 0a1.3 1.3 0 1 1 0 2.6 1.3 1.3 0 0 1 0-2.6zM8 9.3a1.3 1.3 0 1 1 0 2.6 1.3 1.3 0 0 1 0-2.6z'),
  clap: full('M1 6.5h14v8H1zM6 8v5l4.5-2.5zM1 5l.8-3h2.4l-.8 3zM5.6 5l.8-3h2.4L8 5zM10.2 5l.8-3h2.4l-.8 3z'), pick: full('M1 6.5h14v8H1zM4 8v5h8V9H8L7 8zM1 5l.8-3h2.4l-.8 3zM5.6 5l.8-3h2.4L8 5zM10.2 5l.8-3h2.4l-.8 3z'),
  hold: full('M2 2.5h3.5v10.5H2zM8 2.5h3.5V6H8z') + `<circle cx="11" cy="11" r="3" fill="none" stroke="currentColor" stroke-width="2"/>` + line('M11 9.5V11h1.5', 1.2), next: full('M2 3v10l7-5zM11 3h3v10h-3z'), sound: full('M1 5.6h3L8.5 2v12L4 10.4H1z') + line('M10.7 5.3a4 4 0 0 1 0 5.4M12.8 3.4a6.6 6.6 0 0 1 0 9.2', 1.5),
  halves: '<path fill="none" stroke="#5881DD" stroke-width="2" d="M8 3a5 5 0 0 0 0 10"/><path fill="none" stroke="#5FDD6E" stroke-width="2" d="M8 3a5 5 0 0 1 0 10"/>', inside: tint('#0B80D7', 'M1 2h14v12H1z') + full('M3 6h10v6H3z'), apart: tint('#0B80D7', 'M5 6h10.5v8.5H5z') + full('M.8 1.8h11v8.4H.8z'), front: tint('#0B80D7', 'M3 4h12.5v10.5H3z') + full('M1 1.8h12.5V12H1z') + tint('#0B80D7', 'M2 2.8h10.5v1.6H2z'),
  corners: ['', 90, 180, 270].map(turn => `<path transform="rotate(${turn || 0} 8 8)" d="M1.5 1.5H7L5.2 3.3l2 2-1.9 1.9-2-2L1.5 7z"/>`).join(''),
}
const icon = (name, more = '') => `<svg viewBox="0 0 16 16" class="${more}">${SHAPES[name]}</svg>`

// The arrows go from room to room; the eye of a line turns its light, as it hides a node.
const arrows = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (line && /^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); if (to) { to.focus(); to.click() } } }

export const host = w => {
  const tabs = (open, ...others) => `<div class="lights-godot-tabs" aria-hidden="true"><b>${open}</b>${others.map(name => `<span>${name}</span>`).join('')}${icon('dots', 'end')}</div>`
  const filter = text => `<span class="lights-godot-filter">${text}${icon('find')}</span>`, node = (level, shape, name, script, open = true) => `<p aria-hidden="true" style="--level:${level}">${open ? icon('down') : ''}<span>${shape}${name}</span>${script ? icon('sheet') : ''}${icon('eye')}</p>`
  return {
    frame: `<div class="lights-godot-bar"><i></i><i></i><i></i><b>lights.tscn - ${w.app}</b>
      <span class="lights-godot-screens" aria-hidden="true">${[['flat', '2D'], ['space', '3D'], ['sheet', 'Script'], ['stick', 'Game'], ['store', 'Asset Store']].map(([shape, name]) => `<span>${icon(shape)}${name}</span>`).join('')}</span>
      <span class="lights-godot-run" aria-hidden="true">${['again', 'pause', 'stop', 'clap', 'pick', 'reel'].map(name => icon(name)).join('')}</span>
      <div class="lights-godot-game" aria-hidden="true"><div class="lights-godot-tabs"><b>${icon('ring')}<span>lights</span>${icon('cross')}</b>${icon('plus')}${icon('dots', 'end')}${icon('corners')}</div>
        <div class="lights-godot-tools">${icon('hold')}${icon('next', 'dim')}<i></i><span>1.0×</span><i></i><span class="lights-godot-set"><b>${icon('stick')}Input</b><span>${icon('halves')}2D</span><span>${icon('ring', 'red')}3D</span></span><i></i>${icon('eye')}${icon('sound')}<span class="lights-godot-size"></span><span class="lights-godot-set"><b>${icon('inside')}</b><span>${icon('front')}</span><span>${icon('apart')}</span></span></div></div></div>`,
    html: `<div class="lights-godot"><div>
      <div class="lights-godot-scene">${tabs('Scene', 'Import')}<div class="lights-godot-head" aria-hidden="true">${icon('plus')}${icon('link')}${filter('Filter Nodes')}${icon('dots')}</div>
        <div class="lights-godot-tree">${node(0, icon('ring', 'two'), 'Home')}${node(1, icon('ring', 'two'), 'Lights', true)}${node(2, icon('ring', 'control'), 'Lamp', true, false)}
          <div role="listbox" aria-label="${w.room}">${w.rooms.map((room, i) => `<div role="option" data-room="${i}" style="--level:2"><span>${icon('bulb', 'two')}${room}</span>${icon('sheet')}<i>${icon('eye')}${icon('shut')}</i></div>`).join('')}</div></div></div>
      <div class="lights-godot-inspector">${tabs('Inspector', 'Signals', 'Groups')}<div class="lights-godot-head" aria-hidden="true">${icon('left', 'dim')}${icon('right', 'dim')}${icon('bulb', 'two')}<b></b>${icon('down', 'end')}${icon('dots')}</div><div class="lights-godot-head" aria-hidden="true">${filter('Filter Properties')}${icon('tools')}</div>
        <p class="lights-godot-class">${icon('gear')}room.gd</p>
        <div class="lights-godot-row"><span>Light</span><div class="lights-godot-spin" data-pull="light" data-inset="9" role="slider" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><b></b><span>%</span><i></i></div></div>
        <div class="lights-godot-row"><span>Colour</span><button type="button" class="lights-godot-colour" data-run="colour"><i></i></button></div>
        <div class="lights-godot-row"><span>Enabled</span><button type="button" class="lights-godot-check" role="checkbox" data-run="turn"><i></i>On</button></div>
        <button type="button" class="lights-godot-button" data-run="dim">${icon('bulb')}<span></span></button>
        <p class="lights-godot-class" aria-hidden="true">${icon('bulb', 'two')}PointLight2D</p>
        <div class="lights-godot-row" aria-hidden="true"><span>Texture</span><span class="lights-godot-filter">&lt;empty&gt;${icon('down')}</span></div>
      </div></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-godot' + s), { light, colour } = home.lamps[home.at], room = w.rooms[home.at], list = $('-tree [role=listbox]'), spin = $('-spin'), check = $('-check'), page = box.querySelector('iframe')
      list.onkeydown = arrows; list.onclick = e => { if (e.target.closest('i')) setTimeout(() => check.click()) }; list.style.setProperty('--at', home.at)
      ;[...list.children].forEach((line, i) => { line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1; line.classList.toggle('off', !home.lamps[i].light) })
      $('-inspector .lights-godot-head b').textContent = room; $('-size').textContent = page ? `${page.clientWidth}x${page.clientHeight}` : ''
      spin.style.setProperty('--at', light); spin.ariaValueNow = light; spin.firstChild.textContent = light
      $('-colour').firstChild.style.background = colour; $('-colour').ariaLabel = `${w.colour}, ${w.colours[COLOURS.indexOf(colour)] ?? colour}`
      check.ariaChecked = light > 0; check.ariaLabel = `Enabled, ${room}`; $('-button').lastChild.textContent = w.less(home.by)
    },
  }
}
