// For C++ and C: a program that draws by itself, without a toolkit. The house from above, its walls and its doors; in each room a disc of its lamp's
// colour, as wide as the lamp is bright; under it a line and its diamond, to pull.
// In hundredths of the drawing: the rooms (left, top, width, height), in the order of the words, and the doors (left, top, which way they turn).
const PLAN = [[0, 0, 56, 60], [56, 0, 44, 37], [56, 37, 44, 23], [0, 60, 42, 40], [42, 60, 58, 40]]
const DOORS = [[56, 43, 'right'], [71, 37, 'up'], [16, 60, 'down'], [74, 60, 'down'], [100, 42, 'left']]

export const host = w => ({
  frame: `<div class="lights-bare-bar"><i></i><i></i><i></i><b>${w.app}</b></div>`,
  html: `<div class="lights-bare"><div class="lights-bare-plan" role="radiogroup" aria-label="${w.room}">${PLAN.map(([x, y, width, height], i) => `<div role="radio" data-room="${i}" style="left:${x}%;top:${y}%;width:${width}%;height:${height}%"><i></i><span>${w.rooms[i]}</span></div>`).join('')}${DOORS.map(([x, y, way]) => `<b class="lights-bare-${way}" style="left:${x}%;top:${y}%"></b>`).join('')}</div>
    <div class="lights-bare-slider" data-pull="light" data-inset="9" role="slider" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><i></i></div></div>`,
  show(box, home) {
    const rooms = [...box.querySelectorAll('.lights-bare [data-room]')], slider = box.querySelector('.lights-bare-slider')
    rooms.forEach((room, i) => { const { light, colour } = home.lamps[i], at = i === home.at; room.style.setProperty('--c', colour); room.style.setProperty('--light', light); room.ariaChecked = at; room.tabIndex = at ? 0 : -1 })
    box.querySelector('.lights-bare').onkeydown = e => { const by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key], from = rooms.indexOf(e.target); if (by && from >= 0) { e.preventDefault(); const to = rooms[(from + by + 5) % 5]; to.focus(); to.click() } }
    slider.style.setProperty('--at', home.lamps[home.at].light); slider.ariaValueNow = home.lamps[home.at].light
  },
})
