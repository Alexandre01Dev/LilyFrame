// Unreal's Level Editor, in a window of macOS, where its menus are in the bar of the system. Over the page, the bar of the viewport; beside it the Outliner, where a room is an
// actor under BP_Lights, and Details, where the category Lights holds what the actor gives to edit: a range, a colour, a bool, and a function called in the editor.
// Nothing is scaled: a row of 20 in the Outliner, of 27 in Details; every size and colour is measured on the pictures of its documentation (.work/embed/engines).
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2']

// Plain shapes of ours, in sixteenths.
const line = (d, width = 1.5) => `<path fill="none" stroke="currentColor" stroke-width="${width}" d="${d}"/>`, full = d => `<path fill-rule="evenodd" d="${d}"/>`, dot = (x, y, r) => `<circle cx="${x}" cy="${y}" r="${r}"/>`, more = '<path fill="none" stroke="#8BC24A" stroke-width="2.4" d="M11.5 8v7M8 11.5h7"/>'
const SHAPES = {
  down: line('M4 6l4 4 4-4'), fold: full('M3 5h10l-5 6.5z'), dots: dot(8, 3, 1.5) + dot(8, 8, 1.5) + dot(8, 13, 1.5), cross: line('M4 4l8 8M12 4l-8 8', 1.8), up: full('M4 10h8L8 6z'),
  peaks: full('M1 12.5h14V14H1zM2 11.5l3-5.5 1.5 2L9 2.5l2 5 1-1 2 5z'), save: full('M2 2h9.5L14 4.5V14H2zM5 3v3.5h5V3zM4.5 9v4h7V9z'), browse: full('M1 3h5l1.5 1.5H14V7h-1.2A4 4 0 0 0 6.3 11.5L7.5 13H1z') + `<circle cx="10.3" cy="10" r="2.6" fill="none" stroke="currentColor" stroke-width="1.5"/>` + line('M12.2 12l2.6 2.8', 1.8),
  pick: full('M7 1l5.5 2.8v4L9 6.5l1.3 6L7 14l-5.5-2.8V3.8z') + full('M10 8l5.5 4.3-2.4.3-1.2 2.2z'), add: full('M7 1l5.5 2.8V7H8.5v2H7v4.5l-5.5-2.3V3.8z') + more, nodes: full('M1 6h4.5v4.5H1zM10.5 1.5H15V6h-4.5zM10.5 10.5H15V15h-4.5z') + line('M5.5 8.2H8V3.8h2.5M8 8v4.7h2.5', 1.3), clap: full('M1 7h14v7.5H1zM1 5.7L14.3 2l.5 1.6L1.5 7.3z'),
  play: full('M3 1.5v13L14 8z'), step: full('M2.5 2h2.5v12H2.5zM7 2v12l7.5-6z'), stop: full('M2 2h12v12H2z'), leave: full('M3 1l10 7H3zM1 11.5h14V14H1z'), boards: full('M5 1h10v8.5h-3L10 7H5z') + full('M4 8.5h5a3 3 0 0 1 3 3c0 2-.4 3.5-1.5 3.5S9 13.5 8 13.5H5C4 13.5 3.5 15 2.5 15S1 13.5 1 11.5a3 3 0 0 1 3-3z'),
  arrow: full('M4 1.5l9 8.5H8.5L6 14.5z'), move: full('M8 0l2.7 3.3H8.8v3.9h3.9V5.3L16 8l-3.3 2.7V8.8H8.8v3.9h1.9L8 16l-2.7-3.3h1.9V8.8H3.3v1.9L0 8l3.3-2.7v1.9h3.9V3.3H5.3z'), turn: line('M12 3.8A6 6 0 1 1 5 2.7', 1.8) + full('M10 1l5 2.5-4.3 3z'), size: line('M2 7v7h7M2.5 2.5h11v11', 1.6) + full('M4.5 7h4.5v4.5H4.5z'), globe: `<circle cx="8" cy="8" r="6.3" fill="none" stroke="currentColor" stroke-width="1.2"/>` + line('M1.7 8h12.6M8 1.7c-3.5 3.5-3.5 9 0 12.6M8 1.7c3.5 3.5 3.5 9 0 12.6', 1.2),
  film: full('M1 3.5h8.5v9H1zM10.5 7l4-3v8l-4-3z'), ball: `<circle cx="8" cy="8" r="6.5" opacity=".75"/>` + `<circle cx="6" cy="5.8" r="2.3" fill="#fff"/>`, eye: full('M8 3C4.7 3 2 4.9.6 8 2 11.1 4.7 13 8 13s6-1.9 7.4-5C14 4.9 11.3 3 8 3zm0 1.5a3.5 3.5 0 1 1 0 7 3.5 3.5 0 0 1 0-7z') + dot(8, 8, 1.9), shut: line('M1.5 7q6.5 5.5 13 0', 1.8) + line('M3.8 9.2l-1.2 1.8M8 10.3v2.4M12.2 9.2l1.2 1.8'), gear: `<circle cx="8" cy="8" r="3.3" fill="none" stroke="currentColor" stroke-width="1.7"/><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="2" stroke-dasharray="2.36 2.35"/>`, panes: line('M2 2.5h12v11H2zM8 2.5v11M2 8h12', 1.3),
  tree: full('M1 2h3v2H1zM5.5 2H15v2.4H5.5zM5.5 7H15v2.4H5.5zM5.5 12H15v2.4H5.5z') + line('M2.5 4v9.2h3M2.5 8.2h3', 1), sift: line('M1.5 4h13M4 8h8M6.5 12h3', 1.8), find: `<circle cx="6.7" cy="6.7" r="4.7" fill="none" stroke="currentColor" stroke-width="1.7"/>` + line('M10.2 10.2l4.6 4.6', 1.9), keep: full('M1 3h5l1.5 1.5H15V13H1zM7.2 6.5V8H5.7v1.6h1.5v1.5h1.6V9.6h1.5V8H8.8V6.5z'),
  lamp: full('M8 5a4 4 0 0 0-2 7.5V14h4v-1.5A4 4 0 0 0 8 5z') + line('M8 .5v2.5M2 3l1.8 1.8M14 3l-1.8 1.8M.8 9h2.4M12.8 9h2.4', 1.4), actor: dot(8, 6, 4.5) + full('M3 15l1.5-3h7L13 15z'), pen: full('M11.5 1L15 4.5 6 13.5 1.5 15 3 10.5z') + line('M8 14.5h7M11 11.5h4', 1.2), lock: line('M9.5 8V4.5a2.5 2.5 0 0 1 5 0V6', 1.6) + full('M3 8h9v6.5H3z'), star: full('M8 1l2.2 4.6 5 .7-3.6 3.5.9 5L8 12.4 3.5 14.8l.9-5L.8 6.3l5-.7z'), rows: line('M2 2.5h12v11H2zM2 6h12M6 6v7.5M2 9.8h12', 1.3), plus: more.replace(/11\.5/g, '8').replace('M8 8v7M8 8h7', 'M8 1.5v13M1.5 8h13'),
}
const icon = (name, more = '') => `<svg viewBox="0 0 16 16" class="${more}">${SHAPES[name]}</svg>`
// The arrows go from room to room; the eye of a row turns its light, as it hides an actor.
const arrows = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (line && /^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); if (to) { to.focus(); to.click() } } }

export const host = w => {
  const menu = (shape, name = '') => `<span>${icon(shape)}${name}${icon('down')}</span>`, tab = (shape, name) => `<div class="lights-unreal-tabs" aria-hidden="true"><b>${icon(shape)}${name}${icon('cross')}</b></div>`
  const actor = (level, shape, name, type) => `<p aria-hidden="true" style="--level:${level}">${icon('fold')}${icon(shape)}<span>${name}</span><small>${type}</small></p>`, search = text => `<span class="lights-unreal-search">${icon('find')}${text}</span>`
  return {
    frame: `<div class="lights-unreal-bar"><p><i></i><i></i><i></i><b>${icon('peaks')}Home</b><span>${w.app}</span></p>
      <div class="lights-unreal-main" aria-hidden="true"><span>${icon('save')}</span><span class="wide">${icon('browse')}</span><i class="wide"></i><span class="lights-unreal-mode">${icon('pick')}Selection Mode${icon('down')}</span><i></i><div class="wide">${menu('add')}${menu('nodes')}${menu('clap')}</div><i class="wide"></i><div class="lights-unreal-play">${icon('play')}${icon('step')}${icon('stop')}${icon('leave')}<u></u>${icon('dots')}</div><i class="wide"></i><div class="wide">${menu('boards', 'Platforms')}</div></div>
      <div class="lights-unreal-view" aria-hidden="true">${menu('pick')}<div>${icon('arrow')}${icon('move')}${icon('turn')}${icon('size')}<u></u>${icon('globe')}${icon('dots')}</div><s></s>${menu('film', 'Perspective')}${menu('ball', 'Lit')}${menu('eye')}${menu('gear')}<span>${icon('dots')}<u></u>${icon('panes')}</span></div></div>`,
    html: `<div class="lights-unreal"><div>
      <div class="lights-unreal-outliner">${tab('tree', 'Outliner')}<div class="lights-unreal-find" aria-hidden="true">${icon('sift')}${icon('down')}${search('Search...')}${icon('keep')}${icon('gear')}</div>
        <p class="lights-unreal-head" aria-hidden="true">${icon('eye')}<span>Item Label${icon('up')}</span><small>Type</small></p>
        <div class="lights-unreal-tree">${actor(0, 'peaks', 'Home (Editor)', 'World')}${actor(1, 'actor', 'BP_Lights', 'BP_Lights')}
          <div role="listbox" aria-label="${w.room}">${w.rooms.map((room, i) => `<div role="option" data-room="${i}" style="--level:2"><i>${icon('eye')}${icon('shut')}</i>${icon('lamp')}<span>${room}</span><small>BP_Room</small></div>`).join('')}</div></div>
        <p class="lights-unreal-count" aria-hidden="true">6 actors (1 selected)</p></div>
      <div class="lights-unreal-details">${tab('pen', 'Details')}<div class="lights-unreal-object" aria-hidden="true">${icon('lamp')}<b></b><span>${icon('plus')}Add</span><span>${icon('nodes')}</span>${icon('lock')}</div>
        <div class="lights-unreal-find" aria-hidden="true">${search('Search')}${icon('rows')}${icon('star')}${icon('gear')}</div><p class="lights-unreal-filter" aria-hidden="true"><span>General</span><span>Actor</span><span>Rendering</span><b>All</b></p>
        <p class="lights-unreal-class">${icon('fold')}Lights</p>
        <div class="lights-unreal-row"><span>Light</span><div class="lights-unreal-spin" data-pull="light" role="slider" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><b></b></div></div>
        <div class="lights-unreal-row"><span>${icon('fold', 'shut')}Colour</span><button type="button" class="lights-unreal-colour" data-run="colour"></button></div>
        <div class="lights-unreal-row"><span>On</span><button type="button" class="lights-unreal-check" role="checkbox" data-run="turn"><i></i></button></div>
        <div class="lights-unreal-row"><button type="button" class="lights-unreal-button" data-run="dim"></button></div>
      </div></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-unreal' + s), { light, colour } = home.lamps[home.at], room = w.rooms[home.at], list = $('-tree [role=listbox]'), spin = $('-spin'), check = $('-check')
      list.onkeydown = arrows; list.onclick = e => { if (e.target.closest('i')) setTimeout(() => check.click()) }
      ;[...list.children].forEach((line, i) => { line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1; line.classList.toggle('off', !home.lamps[i].light) })
      $('-object b').textContent = room; spin.style.setProperty('--at', light); spin.ariaValueNow = light; spin.firstChild.textContent = `${light} %`
      $('-colour').style.background = colour; $('-colour').ariaLabel = `${w.colour}, ${w.colours[COLOURS.indexOf(colour)] ?? colour}`
      check.ariaChecked = light > 0; check.ariaLabel = `On, ${room}`; $('-button').textContent = w.less(home.by)
    },
  }
}
