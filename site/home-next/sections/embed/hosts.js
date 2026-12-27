// The program around the page, in three flat drawings of the same five lamps: a toolkit's own controls, a terminal, and a program that draws by itself.
// Each gives { html, show(box, home) }; what one does in them is heard by embed.js, from data-room, the names of the radios and data-run.
export const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2']
// The house seen from above, in hundredths: the rooms (left, top, width, height), and the doors (left, top, which way they turn).
const PLAN = [[0, 0, 56, 60], [56, 0, 44, 37], [56, 37, 44, 23], [0, 60, 42, 40], [42, 60, 58, 40]]
const DOORS = [[56, 43, 'right'], [71, 37, 'up'], [16, 60, 'down'], [74, 60, 'down'], [100, 42, 'left']]
const radio = (name, i) => `<input type="radio" name="embed-${name}" value="${i}">`, group = said => `role="radiogroup" aria-label="${said}"`
const list = w => `<div class="embed-list" ${group(w.room)}>${w.rooms.map((name, i) => `<label data-room="${i}">${radio('room', i)}<span>${name}</span><span></span></label>`).join('')}</div>`
const plan = (w, alone) => `<div class="embed-plan" ${alone ? group(w.room) : 'aria-hidden="true"'}>${PLAN.map(([x, y, width, height], i) => `<label data-room="${i}" style="left:${x}%;top:${y}%;width:${width}%;height:${height}%">${alone ? radio('room', i) : ''}<span>${w.rooms[i]}</span></label>`).join('')}${DOORS.map(([x, y, way]) => `<i class="embed-door-${way}" style="left:${x}%;top:${y}%"></i>`).join('')}</div>`
const paintPlan = (box, home) => box.querySelectorAll('.embed-plan label').forEach((room, i) => { const { light, colour } = home.lamps[i]; room.style.setProperty('--c', colour); room.style.setProperty('--level', light); room.classList.toggle('here', i === home.at) })
const check = (box, name, value) => { const input = box.querySelector(`[name=embed-${name}][value="${value}"]`); if (input) input.checked = true }
const write = (box, text) => box.querySelectorAll('.embed-list label').forEach((room, i) => { room.lastChild.textContent = text(i) })

export const HOSTS = {
  kit: w => ({
    html: `${list(w)}${plan(w)}<div class="embed-tray"><button type="button" data-run="dim"></button><div ${group(w.colour)}>${COLOURS.map((c, i) => `<label class="embed-well" style="--c:${c}"><input type="radio" name="embed-colour" value="${c}" aria-label="${w.colours[i]}"></label>`).join('')}</div></div>`,
    show(box, home) {
      write(box, i => home.lamps[i].light ? home.lamps[i].light + w.percent : w.off); paintPlan(box, home); box.querySelector('[data-run]').textContent = w.less(home.by)
      check(box, 'room', home.at); check(box, 'colour', home.lamps[home.at].colour)
    },
  }),
  terminal: w => ({
    html: `<div class="embed-screen"><p class="embed-prompt"></p>${list(w)}<p class="embed-log" role="log"></p></div>`,
    show(box, home) {
      box.querySelector('.embed-prompt').textContent = '$ ' + home.program.run; box.querySelector('.embed-log').textContent = home.said.join('\n')
      write(box, i => String(home.lamps[i].light).padStart(3)); check(box, 'room', home.at)
    },
  }),
  bare: w => ({ html: plan(w, true), show(box, home) { paintPlan(box, home); check(box, 'room', home.at) } }),
}
