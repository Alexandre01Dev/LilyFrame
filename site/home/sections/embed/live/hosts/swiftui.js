// SwiftUI on macOS 26, in the dark: a sidebar List with its badges, a grouped Form (Toggle, Slider, LabeledContent), a button in the toolbar.
// Every size and colour is read in the picture of the real program: .work/embed/real/swiftui (Lights.swift, drawn by macOS itself at twice its size).
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2'], WATTS = 9
const OWN = {
  en: { list: 'Rooms', lamp: 'Lamp', brightness: 'Brightness', colour: 'Colour', all: 'All lamps' },
  fr: { list: 'Pièces', lamp: 'Lampe', brightness: 'Luminosité', colour: 'Couleur', all: 'Toutes les lampes' },
}
// The arrows go from line to line, as in any List.
const arrows = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (line && /^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); if (to) { to.focus(); to.click() } } }
// The mouse chooses a line as soon as it is pressed; a finger may be scrolling, so its line waits for the click.
const pressed = e => { if (e.pointerType === 'mouse' && !e.button) e.target.closest('[data-room]')?.click() }

export const host = w => {
  const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', own = OWN[lang]
  return {
    frame: `<div class="lights-swiftui-bar"><i></i><i></i><i></i><b>${w.app}</b><button type="button" data-run="dim"></button></div>`,
    html: `<div class="lights-swiftui"><div>
      <div class="lights-swiftui-list"><p>${own.list}</p><div role="listbox" aria-label="${own.list}">${w.rooms.map((room, i) => `<div role="option" data-room="${i}"><i></i><span>${room}</span><b></b></div>`).join('')}</div></div>
      <div class="lights-swiftui-form"><p></p>
        <div>
          <div><span>${own.lamp}</span><button type="button" class="lights-swiftui-toggle" role="switch" data-run="turn"><i></i></button></div>
          <div><span>${own.brightness}</span><div class="lights-swiftui-slider" data-pull="light" data-inset="10" role="slider" tabindex="0" aria-label="${own.brightness}" aria-valuemin="0" aria-valuemax="100"><i></i></div></div>
          <div><span>${own.colour}</span><span class="lights-swiftui-wells" role="radiogroup" aria-label="${w.colour}">${COLOURS.map((c, i) => `<input type="radio" name="embed-colour" value="${c}" style="--c:${c}" aria-label="${w.colours[i]}">`).join('')}</span></div>
        </div>
        <div><div><span>${own.all}</span><span class="lights-swiftui-sum"></span></div></div>
      </div></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-swiftui' + s), { light, colour } = home.lamps[home.at], list = $('-list [role=listbox]'), slider = $('-slider'), toggle = $('-toggle')
      list.onkeydown = arrows; list.onpointerdown = pressed
      ;[...list.children].forEach((line, i) => {
        const { light, colour } = home.lamps[i], [bulb, , badge] = line.children
        line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1; bulb.style.setProperty('--c', colour); bulb.style.setProperty('--strength', light && 30 + light / 1.4 + '%')
        bulb.className = light ? '' : 'off'; badge.textContent = light ? light + w.percent : w.off
      })
      $('-form p').textContent = w.rooms[home.at]; $('-bar button').textContent = w.less(home.by)
      toggle.ariaChecked = light > 0; toggle.setAttribute('aria-label', own.lamp + ' ' + w.rooms[home.at])
      slider.style.setProperty('--at', light); slider.ariaValueNow = light
      box.querySelectorAll('.lights-swiftui-wells input').forEach(input => { input.checked = input.value === colour })
      const watts = home.lamps.reduce((sum, lamp) => sum + lamp.light * WATTS / 100, 0)
      $('-sum').textContent = watts.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + (lang === 'fr' ? '\u202f' : ' ') + 'W'
    },
  }
}
