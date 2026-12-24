// Avalonia's Fluent theme in the dark, in a window of macOS: a ListBox, a Slider, a ToggleSwitch, four RadioButtons, a Button.
// Sizes and colours are those of the theme's source (.work/embed/avalonia-fluent.md); the title bar is measured on a real window (.work/embed/real/avalonia).
const COLOURS = ['#FFC24D', '#F78BB6', '#5CC582', '#EFF7F2']
const OWN = { en: { light: 'Light', on: 'On', off: 'Off' }, fr: { light: 'Lumière', on: 'Allumée', off: 'Éteinte' } }
// The arrows go from line to line, as in any ListBox.
const arrows = e => { const line = e.target.closest('[data-room]'), to = { ArrowDown: line?.nextElementSibling, ArrowUp: line?.previousElementSibling }[e.key]; if (line && /^Arrow(Up|Down)$/.test(e.key)) { e.preventDefault(); if (to) { to.focus(); to.click() } } }
// The mouse chooses a line as soon as it is pressed; a finger may be scrolling, so its line waits for the click.
const pressed = e => { if (e.pointerType === 'mouse' && !e.button) e.target.closest('[data-room]')?.click() }

export const host = w => {
  const own = OWN[document.documentElement.lang] ?? OWN.en
  return {
    frame: `<div class="lights-avalonia-bar"><i></i><i></i><i></i><span>${w.app}</span></div>`,
    html: `<div class="lights-avalonia"><div class="lights-avalonia-grid">
      <div class="lights-avalonia-list" role="listbox" aria-label="${w.room}">${w.rooms.map((room, i) => `<div role="option" data-room="${i}"><span>${room}</span><span></span></div>`).join('')}</div>
      <div class="lights-avalonia-panel">
        <p>${own.light}</p>
        <div class="lights-avalonia-slider" data-pull="light" data-inset="10" role="slider" tabindex="0" aria-label="${w.light}" aria-valuemin="0" aria-valuemax="100"><i></i></div>
        <button type="button" class="lights-avalonia-switch" role="switch" data-run="turn"><i></i><span></span></button>
        <div class="lights-avalonia-radios" role="radiogroup" aria-label="${w.colour}">${COLOURS.map((c, i) => `<label><input type="radio" name="embed-colour" value="${c}"><i></i><b style="background:${c}"></b><span>${w.colours[i]}</span></label>`).join('')}</div>
        <button type="button" class="lights-avalonia-button" data-run="dim"></button>
      </div></div></div>`,
    show(box, home) {
      box = box.closest('.embed-window') ?? box
      const $ = s => box.querySelector('.lights-avalonia' + s), { light, colour } = home.lamps[home.at], list = $('-list'), slider = $('-slider'), lamp = $('-switch')
      list.onkeydown = arrows; list.onpointerdown = pressed
      ;[...list.children].forEach((line, i) => { line.ariaSelected = i === home.at; line.tabIndex = i === home.at ? 0 : -1; line.lastChild.textContent = home.lamps[i].light + w.percent })
      slider.style.setProperty('--at', light); slider.ariaValueNow = light
      lamp.ariaChecked = light > 0; lamp.lastChild.textContent = light ? own.on : own.off; lamp.setAttribute('aria-label', w.rooms[home.at])
      box.querySelectorAll('.lights-avalonia-radios input').forEach(input => { input.checked = input.value === colour })
      $('-button').textContent = w.less(home.by)
    },
  }
}
