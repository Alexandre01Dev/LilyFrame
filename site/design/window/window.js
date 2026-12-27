// The chat in its window. It never speaks first: one writes, the message arrives, a frog answers once, then all is quiet again.
export function chat(root) {
  const form = root.querySelector('form'), box = form.querySelector('input'), said = root.querySelector('.said')
  const [mine, answer] = root.querySelector('template').content.children
  let clock = 0
  const speaks = who => { for (const f of root.querySelectorAll('[data-who]')) f.classList.toggle('on', f.dataset.who === who) }
  const say = (line, text) => { const li = document.importNode(line, true); if (text) li.append(text); said.querySelector('.new')?.classList.remove('new'); li.className = 'new'; said.append(li); while (said.children.length > 3) said.firstElementChild.remove() }
  const later = (ms, f) => { clearTimeout(clock); clock = setTimeout(f, ms) }
  form.addEventListener('submit', e => {
    e.preventDefault(); const text = box.value.trim(); if (!text) return
    box.value = ''; speaks(); say(mine, text)
    later(1100, () => { speaks('moss'); say(answer); later(2600, () => speaks()) })
  })
}
