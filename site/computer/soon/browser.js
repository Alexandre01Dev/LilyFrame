// The window of Unbound Browser (its sizes, colours and signs are those of ../../unbound/), with the game shelf in it. Its buttons work: the page (shelf/) keeps its own way back and says when something happens.
const icon = d => `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="${d}"/></svg>`
const ICONS = {
  back: 'M12.5 4.5 7 10l5.5 5.5', forward: 'M7.5 4.5 13 10l-5.5 5.5', reload: 'M15.5 10a5.5 5.5 0 1 1-1.6-3.9L15.5 7.7M15.5 4v3.7h-3.7',
  lock: 'M6 9.5h8v6H6zM7.5 9.5V7a2.5 2.5 0 0 1 5 0v2.5', star: 'M10 3.8l1.9 4 4.4.5-3.3 3 .9 4.4L10 13.5l-3.9 2.2.9-4.4-3.3-3 4.4-.5z', close: 'M6.5 6.5l7 7M13.5 6.5l-7 7', plus: 'M10 4.5v11M4.5 10h11', windows: 'M7.5 4.5h8v6.5h-8zM12 13.5v2h-8V9h2', dots: 'M5 10h.01M10 10h.01M15 10h.01',
}

/** Fills `root`; `ready(page)` is called when the page is there, `touched()` when the visitor uses a button of the window, `changed(where)` at each thing the page says. */
export function browser(root, t, lang, { ready, touched, changed }) {
  const tool = k => `<button type="button" class="${k}" aria-label="${t[k]}">${icon(ICONS[k])}</button>`
  root.innerHTML = `<div class="strip" aria-hidden="true"><span class="tab"><i></i>${t.tab}${icon(ICONS.close)}</span>${icon(ICONS.plus)}</div>
<div class="bar">${tool('back')}${tool('forward')}${tool('reload')}<p class="address">${icon(ICONS.lock)}<span></span>${icon(ICONS.star)}</p><small aria-hidden="true">V8</small>${icon(ICONS.windows)}${icon(ICONS.dots)}</div>
<div class="view"><iframe title="${t.window}" src="${new URL(`shelf/${lang}.html`, import.meta.url)}"></iframe><div class="over" aria-hidden="true"></div></div>`
  const $ = s => root.querySelector(s), frame = $('iframe')
  const show = () => { const { shelf } = frame.contentWindow; $('.address span').textContent = `https://${t.address}/${shelf.path}`; $('.back').disabled = !shelf.back; $('.forward').disabled = !shelf.forward }
  for (const [k, act] of Object.entries({ back: s => s.move(-1), forward: s => s.move(1), reload: s => s.reload() })) $('.' + k).onclick = () => { touched(); act(frame.contentWindow.shelf) }
  const wait = () => { // the page's script is a module: it comes a moment after the page
    const { contentDocument: doc, contentWindow: win } = frame
    if (!win.shelf) return setTimeout(wait, 30)
    for (const what of ['went', 'changed']) doc.addEventListener(what, () => { show(); changed(what) })
    show(); ready(win)
  }
  frame.onload = wait
  return { over: $('.over'), frame }
}
