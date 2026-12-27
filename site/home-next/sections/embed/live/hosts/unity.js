// Unity's editor in its dark theme, in a window of macOS, laid out as one often does: the Game view, then the Hierarchy, then the Inspector. The main toolbar holds
// Play, Pause and Step. A room is a GameObject under Lights; its component, Lights (Script), shows what a script serializes: a range, a colour, a bool, and a button.
// Nothing is scaled: a line of 18, a row of 16, a title of 21, as the manual's pictures show them (.work/embed/engines); the colours are the theme's own values.
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2']

// Plain shapes of ours, in sixteenths.
const line = (d, width = 1.4) => `<path fill="none" stroke="currentColor" stroke-width="${width}" d="${d}"/>`, full = d => `<path fill-rule="evenodd" d="${d}"/>`, dot = (x, y, r) => `<circle cx="${x}" cy="${y}" r="${r}"/>`, stroke = (colour, d) => `<path fill="none" stroke="${colour}" stroke-width="3" d="${d}"/>`
const sheet = (paper, mark) => `<path fill="${paper}" d="M3 1h7.5L14 4.5V15H3z"/><path fill="none" stroke="${mark}" stroke-width="1.3" d="M7.2 5.5l-1 7M10.8 5.5l-1 7M5.3 7.6h6.7M4.9 10.4h6.7"/>`
const SHAPES = {
  down: full('M3.5 5.5h9L8 11z'), dots: dot(8, 3, 1.5) + dot(8, 8, 1.5) + dot(8, 13, 1.5), plus: line('M8 1.5v13M1.5 8h13', 2.2), list: line('M5 4h10M7 8h8M7 12h8') + dot(2, 4, 1) + dot(4, 8, 1) + dot(4, 12, 1), lock: line('M3 8h10v6H3zM5.5 8V4.5a2.7 2.7 0 0 1 5.4 0'), grid: line('M5.3 1.5v13M10.7 1.5v13M1.5 5.3h13M1.5 10.7h13'),
  pad: full('M4.5 4h7A4 4 0 0 1 15.5 8a4 4 0 0 1-7 2.6h-1A4 4 0 0 1 .5 8a4 4 0 0 1 4-4zm-.7 2.2v1.1H2.7v1.4h1.1v1.1h1.4V8.7h1.1V7.3H5.2V6.2zM11 6.5v1.4h1.4V6.5zm1.3 1.7v1.4h1.4V8.2z'), about: full('M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zM7 3.5h2v2H7zm-.7 3.3H9v4h1V12.4H6.2v-1.6h1V8.4h-.9z'), ask: full('M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zM8 3.5c1.8 0 2.9 1 2.9 2.4 0 1.7-2 1.9-2 3.3H7.2c0-2.2 1.9-2.3 1.9-3.3 0-.6-.4-.9-1.1-.9-.8 0-1.2.5-1.2 1.2H5.1C5.1 4.6 6.2 3.5 8 3.5zM7.1 10.4h1.9v1.9H7.1z'),
  find: line('M10.5 6.5a4 4 0 1 1-8 0 4 4 0 0 1 8 0M9.5 9.5l5 5', 1.6), apart: line('M5 1.5h9.5V11H5zM5 8H1.5v6.5H8V11M8 8l3.8-3.8M8.8 4h3v3', 1.3), set: line('M1 5h14M1 11h14', 1.3) + line('M10.5 2v6M5.5 8v6', 2), aim: `<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.3"/>` + dot(8, 8, 2),
  cube: line('M8 1.5l5.8 3.2v6.6L8 14.5l-5.8-3.2V4.7zM2.2 4.7L8 7.9l5.8-3.2M8 7.9v6.6', 1.2), block: full('M8 1l5.5 3L8 7 2.5 4zM2 5l5.5 3v6.7L2 11.7zM14 5L8.5 8v6.7L14 11.7z'), axes: stroke('#A6E22E', 'M8 8V2') + stroke('#F0744F', 'M8 9l5.5 3') + stroke('#62C4EC', 'M8 9l-5.5 3'), code: sheet('#EDEDED', '#2E7D32'), pale: sheet('#8A8A8A', '#383838'),
  who: `<circle cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" stroke-width="1.3"/>` + dot(8, 6.5, 2.3) + full('M3.8 12.2a5 5 0 0 1 8.4 0A6 6 0 0 1 8 14a6 6 0 0 1-4.2-1.8z'), bag: full('M1.8 5h12.4v10H1.8z') + line('M5.3 7V3.8a2.7 2.7 0 0 1 5.4 0V7', 1.2), box: full('M1 2h14v3.5H1zM2 6.5h12V14H2zM6 8.5V10h4V8.5z'), spark: full('M6.5 4L8 8.5 12.5 10 8 11.5 6.5 16 5 11.5.5 10 5 8.5zM12.5 1l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2L9.5 4l2.2-.8z'),
  play: full('M4 2.5v11L13 8z'), pause: full('M4 3h3v10H4zM9 3h3v10H9z'), step: full('M2.5 3v10L10 8zM11 3h2v10h-2z'), cloud: full('M4.3 13a3.3 3.3 0 0 1-.5-6.6A4.5 4.5 0 0 1 12.3 6 3.5 3.5 0 0 1 12 13z'), past: line('M2.8 5.5A6 6 0 1 1 2 8.5M2 2.5v3.5h3.5M8 5v3.5l2.5 1.5', 1.3), frame: line('M2 2.5h12v11H2z', 1.4) + full('M4 4.5h4v4H4zM9.2 4.5H12v7H9.2zM4 9.7h4v1.8H4z'),
  sound: full('M1.5 5.7h2.7L8.3 2.5v11L4.2 10.3H1.5z') + line('M10.3 5.5a3.6 3.6 0 0 1 0 5M12.3 3.7a6.2 6.2 0 0 1 0 8.6', 1.3), keys: line('M1 3.5h14v9H1zM1 6.5h14M1 9.5h14M5 3.5v3M9 3.5v3M12 3.5v3M3.5 6.5v3M7 6.5v3M10.5 6.5v3', 1.1), drop: full('M12.7 1.2a2 2 0 0 1 2.1 2.1c0 .8-.4 1.3-.9 1.8l-1 1 .6.7-1.3 1.3L7.9 3.8l1.3-1.3.7.6 1-1c.5-.5 1-.9 1.8-.9zM7.3 5.5l3.2 3.2-5.6 5.6-2.9.8-.8-.8.8-2.9zm0 1.9l-4 4-.4 1.7 1.7-.4 4-4z'),
}
const icon = (name, more = '') => `<svg viewBox="0 0 16 16" class="${more}">${SHAPES[name]}</svg>`
const arrows = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (line && /^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); if (to) { to.focus(); to.click() } } }

export const host = w => {
  const menu = (shape, name = '') => `<span>${shape && icon(shape)}${name}${icon('down')}</span>`, tabs = (shape, name, lock = icon('lock')) => `<div class="lights-unity-tabs" aria-hidden="true"><b>${icon(shape)}${name}</b><i></i>${lock}${icon('dots')}</div>`
  const thing = (level, name, open, shape = 'cube') => `<p aria-hidden="true" style="--level:${level}"${shape === 'block' ? ' class="lights-unity-scene"' : ''}>${open === undefined ? '' : icon('down', open ? 'fold' : 'fold shut')}${icon(shape)}<span>${name}</span>${shape === 'block' ? icon('dots') : ''}</p>`
  const tools = `<i></i>${icon('ask')}${icon('set')}${icon('dots')}`, part = (shape, name, on, open = true) => `<p class="lights-unity-part" aria-hidden="true">${icon('down', open ? 'fold' : 'fold shut')}${icon(shape)}${on ? '<u></u>' : ''}<b>${name}</b>${tools}</p>`
  return {
    frame: `<div class="lights-unity-bar"><p><i></i><i></i><i></i><b>Home - ${w.app}<span> - macOS &lt;Metal&gt;</span></b></p>
      <div aria-hidden="true"><div>${menu('who')}${menu('bag', 'Asset Store')}<span>${icon('box')}</span>${menu('spark', 'AI')}</div><div class="lights-unity-play"><b>${icon('play')}</b><b>${icon('pause')}</b><b>${icon('step')}</b></div><div><span>${icon('cloud')}</span><span>${icon('past')}</span><span>${icon('find')}</span>${menu('frame', 'Layout')}<span>${icon('ask')}</span><span>${icon('dots')}</span></div></div>
      <div class="lights-unity-game" aria-hidden="true"><div class="lights-unity-tabs"><span>${icon('grid')}Scene</span><b>${icon('pad')}Game</b><i></i>${icon('dots')}</div>
        <div class="lights-unity-tools">${menu('', 'Game')}${menu('', 'Display 1')}${menu('', 'Free Aspect')}<span>Scale<i></i>1x</span><span>${icon('sound')}</span><span>${icon('keys')}</span><span class="dim">Stats</span>${menu('', 'Gizmos')}</div></div></div>`,
    html: `<div class="lights-unity"><div>
      <div class="lights-unity-tree">${tabs('list', 'Hierarchy')}<div class="lights-unity-find" aria-hidden="true">${icon('plus')}${icon('down')}<span>${icon('find')}<i></i>All</span>${icon('apart')}</div>
        ${thing(0, 'Home', true, 'block')}<div>${thing(1, 'Main Camera')}${thing(1, 'Canvas', false)}${thing(1, 'Lights', true)}
        <div role="listbox" aria-label="${w.room}">${w.rooms.map((room, i) => `<div role="option" data-room="${i}" style="--level:2">${icon('cube')}<span>${room}</span></div>`).join('')}</div>${thing(1, 'EventSystem')}</div></div>
      <div class="lights-unity-inspector">${tabs('about', 'Inspector')}
        <div class="lights-unity-object" aria-hidden="true">${icon('cube')}${icon('down', 'under')}<u></u><b></b><u class="off"></u><span>Static</span>${icon('down')}<span>Tag</span><span class="lights-unity-menu">Untagged${icon('down')}</span><span>Layer</span><span class="lights-unity-menu">Default${icon('down')}</span></div>
        ${part('axes', 'Transform', false, false)}${part('code', 'Lights (Script)', true)}
        <div class="lights-unity-row off" aria-hidden="true"><span>Script</span><span class="lights-unity-held">${icon('pale')}Lights<i></i>${icon('aim')}</span></div>
        <div class="lights-unity-row"><span>Light</span><div class="lights-unity-slide" data-pull="light" data-inset="5" role="slider" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><i></i></div><output aria-hidden="true"></output></div>
        <div class="lights-unity-row"><span>Colour</span><button type="button" class="lights-unity-colour" data-run="colour"><i></i>${icon('drop')}</button></div>
        <div class="lights-unity-row"><span>On</span><button type="button" class="lights-unity-check" role="checkbox" data-run="turn"><u></u></button></div>
        <button type="button" class="lights-unity-button" data-run="dim"></button>
        <p class="lights-unity-more" aria-hidden="true"><span class="lights-unity-button">Add Component</span></p>
      </div></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-unity' + s), { light, colour } = home.lamps[home.at], room = w.rooms[home.at], list = $('-tree [role=listbox]'), slide = $('-slide'), check = $('-check')
      list.onkeydown = arrows; [...list.children].forEach((line, i) => { line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1; line.classList.toggle('off', !home.lamps[i].light) })
      $('-object b').textContent = room; slide.style.setProperty('--at', light); slide.ariaValueNow = light; slide.nextSibling.textContent = light
      $('-colour').firstChild.style.background = colour; $('-colour').ariaLabel = `${w.colour}, ${w.colours[COLOURS.indexOf(colour)] ?? colour}`
      check.ariaChecked = light > 0; check.ariaLabel = `On, ${room}`; $('-button').textContent = w.less(home.by)
    },
  }
}
