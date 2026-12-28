// The page's own stopwatch: the same file, added in the same way, for every engine that runs JavaScript. It does nothing
// unless `__bench` says what to measure, and it is never there while memory is weighed.
//
// A gesture is timed from just before the page's control is used by script to the start of the second image after it: the
// first image drawn after the change is then finished. An image's duration is the time between two calls of
// requestAnimationFrame. What this cannot see: the way of a real key or click from the keyboard to the page, and of the
// finished image to the screen.
(() => {
  const B = globalThis.__bench; if (!B) return
  const now = () => performance.now(), wait = ms => new Promise(r => setTimeout(r, ms)), frame = () => new Promise(r => requestAnimationFrame(r)), $ = s => document.querySelector(s)
  const tenth = v => Math.round(v * 10) / 10, pack = list => list.map(v => Math.max(0, Math.round(v * 10)).toString(36)).join('.')
  const gap = k => 130 + k * 37 % 90                      // never in step with the screen
  let serial = 0
  async function emit(test, data) {
    const text = JSON.stringify(data).replace(/\s/g, c => '\\u' + c.charCodeAt().toString(16).padStart(4, '0')), size = 800, of = Math.max(1, Math.ceil(text.length / size))
    for (let k = 0; k < of; k++) { const line = `BENCH ${++serial} ${test} ${k + 1}/${of} ${text.slice(k * size, (k + 1) * size)}`; document.title = line; console.log(line); await wait(70) }
  }
  const put = (box, text) => { box.value = text; box.dispatchEvent(new Event('input', { bubbles: true })) }
  const layout = n => { document.body.style.width = n === null ? '' : `calc(100% - ${n}px)` }

  /** What each page offers: the same gestures, by their name. `ready` prepares one, outside of its time. */
  const pages = {
    chat() {
      const box = $('.small-chat input'), send = $('.small-chat form button'), last = () => $('.said li:last-child').textContent
      return { arrive: n => say('moss', `Message ${n}`), scroll: null, theme: null, gestures: {
        click: { ready: n => { box.value = `Click ${n}` }, act: () => send.click(), seen: n => last().includes(`Click ${n}`) },
        letter: { ready: n => { if (n % 20 === 0) box.value = '' }, act: n => put(box, box.value + 'abcdefghij'[n % 10]), seen: n => box.value.endsWith('abcdefghij'[n % 10]) },
        width: { act: n => layout(n % 2 ? 0 : 60), seen: () => true },
      } }
    },
    lantern() {
      const box = $('#text'), list = $('#scroller'); let button, was
      const reaction = () => { const all = [...document.querySelectorAll('.marks button')].filter(b => { const r = b.getBoundingClientRect(); return r.top > 60 && r.bottom < innerHeight - 60 }); return all[0] ?? $('.marks button') }
      return { arrive: n => receive({ who: n % 8, text: `Message ${n}` }), scroll: list, theme: () => $('#theme').click(), gestures: {
        click: { ready: () => { button = reaction(); was = button.textContent }, act: () => button.click(), seen: () => button.textContent !== was },
        letter: { ready: n => { if (n % 20 === 0) box.value = '' }, act: n => put(box, box.value + 'abcdefghij'[n % 10]), seen: n => box.value.endsWith('abcdefghij'[n % 10]) },
        search: { act: n => put($('#search'), n % 2 ? '' : 'lantern'), seen: n => $('#found').hidden === (n % 2 === 1) },
        scroll: { ready: () => { was = list.scrollTop }, act: n => { list.scrollTop += n % 2 ? 300 : -300 }, seen: () => list.scrollTop !== was },
        pictures: { act: n => (n % 2 ? $('#gallery [data-close]') : $('#open-gallery')).click(), seen: n => $('#gallery').hidden === (n % 2 === 1) },
        theme: { ready: () => { was = document.body.dataset.theme }, act: () => $('#theme').click(), seen: () => document.body.dataset.theme !== was },
        room: { act: n => document.querySelectorAll('#rooms button')[n % 2 ? 0 : 1].click(), seen: n => $('#room-name').textContent === rooms[n % 2 ? 0 : 1].name },
        width: { act: n => layout(n % 2 ? 0 : 60), seen: () => true },
      } }
    },
  }
  async function timed(gesture, n) {
    gesture.ready?.(n); if (gesture.ready) { await frame(); await frame() }
    const t = now(); gesture.act(n); await frame(); await frame()
    return { ms: now() - t, seen: gesture.seen(n) }
  }
  /** Every image's duration while `during` runs. */
  async function record(during) {
    const durations = []; let on = true, last, over
    const ended = new Promise(r => { over = r }), loop = () => { const t = now(); durations.push(t - last); last = t; if (on) requestAnimationFrame(loop); else over() }
    await frame(); last = now(); const from = last; requestAnimationFrame(loop)
    const more = await during(() => now() - from); on = false; await ended
    return { durations, ...more }
  }

  const tests = {
    async click(page) { return many(page.gestures.click) },
    async letter(page) { return many(page.gestures.letter) },
    async lag(page) {
      // Two hundred messages in two seconds, the same number at the same moment for every engine; a click asked every
      // hundred milliseconds. A click's time starts when it was asked, not when the page found time for it.
      const from = now(), waits = []; let said = 0, over = false
      const arrive = async () => { while (said < 200) { while (said < Math.min(200, Math.floor((now() - from) / 10))) page.arrive(++said); await wait(0) } over = true }
      const all = [arrive()]
      for (let k = 0; k < 20; k++) all.push((async () => { const at = from + 40 + k * 100; await wait(Math.max(0, at - now())); page.gestures.letter.act(k); await frame(); await frame(); waits.push(tenth(now() - at)) })())
      await Promise.all(all); return { waits, all: tenth(now() - from) }
    },
    async cold(page) {
      const sorts = {}
      for (const [name, g] of Object.entries(page.gestures)) {
        const r = await record(async () => { const t = await timed(g, 0); await wait(500); return { t } })
        sorts[name] = { cold: tenth(r.t.ms), image: tenth(Math.max(...r.durations)), warm: [], images: [] }
      }
      for (let n = 1; n <= 11; n++) for (const [name, g] of Object.entries(page.gestures)) {
        const r = await record(async () => { const t = await timed(g, n); await wait(120); return { t } })
        sorts[name].warm.push(tenth(r.t.ms)); sorts[name].images.push(tenth(Math.max(...r.durations)))
      }
      return { sorts }
    },
    async idle() { return packed(await record(() => wait(10000))) },
    async scroll(page) {
      const s = page.scroll; if (!s) return { none: 'no list that scrolls' }
      s.scrollTop = s.scrollHeight; await wait(300); let way = -1, done = false
      return packed(await record(async () => { const step = () => { if (done) return; const was = s.scrollTop; s.scrollTop += way * 24; if (s.scrollTop === was && (was <= 0 || was + s.clientHeight >= s.scrollHeight - 2)) way = was <= 0 ? 1 : -1; requestAnimationFrame(step) }; requestAnimationFrame(step); await wait(30000); done = true }))
    },
    async burst(page) {
      return packed(await record(async at => {
        const from = now(); let said = 0, typed = 0
        while (now() - from < 6000) { const t = now() - from; while (said < Math.min(600, Math.floor(t / 10))) page.arrive(++said); if (typed < t / 120) page.gestures.letter.act(typed++); await wait(0) }
      }))
    },
    async restyle(page) {
      return packed(await record(async at => {
        const marks = []
        if (page.theme) for (let k = 0; k < 10; k++) { if (k === 0) marks.push(at()); page.theme(); await wait(500) }
        marks.push(at()); for (let k = 0; k < 90; k++) { layout(Math.round(60 * Math.abs(Math.sin(k / 14)))); await frame() }
        layout(null); return { marks }
      }))
    },
    async long(page) {
      // Ten minutes, one light gesture every two seconds. The images are counted by their duration (tenths of a
      // millisecond), and each one over 25 ms is kept with its moment.
      const counts = new Map(), slow = [], names = Object.keys(page.gestures), end = now() + B.minutes * 60000; let on = true, last = await frame().then(now); const from = last
      const loop = () => { const t = now(), d = t - last, k = Math.round(d * 10); counts.set(k, (counts.get(k) ?? 0) + 1); if (d > 25 && slow.length < 4000) slow.push([Math.round(last - from), tenth(d)]); last = t; if (on) requestAnimationFrame(loop) }
      const began = Date.now(); requestAnimationFrame(loop)
      for (let n = 0; now() < end; n++) { const g = page.gestures[names[n % names.length]]; g.ready?.(n); g.act(Math.floor(n / names.length)); await wait(2000) }
      on = false; return { counts: [...counts].sort((a, b) => a[0] - b[0]), slow, at: began }
    },
  }
  const packed = r => ({ ...r, durations: pack(r.durations), ...(r.marks ? { marks: r.marks.map(Math.round) } : {}) })
  async function many(gesture) { const ms = []; let lost = 0; for (let n = 0; n < B.gestures; n++) { const r = await timed(gesture, n); if (r.seen) ms.push(tenth(r.ms)); else lost++; await wait(gap(n)) } return { ms, lost } }

  const go = async () => {
    await frame(); await frame(); await emit('start', { at: Date.now() })
    const said = $('.said li:last-child, .message:last-child p'), box = said?.getBoundingClientRect()
    await emit('about', { width: innerWidth, height: innerHeight, scale: devicePixelRatio, last: (said?.textContent ?? '').trim().replace(/\s+/g, '_'), drawn: box ? [Math.round(box.left), Math.round(box.top), Math.round(box.width), Math.round(box.height)] : null, visible: document.visibilityState })
    await wait(B.settle ?? 1500); const page = pages[B.page]()
    for (const name of B.tests) { try { await emit(name, await tests[name](page)) } catch (e) { await emit(name, { error: String(e?.message ?? e).replace(/\s+/g, '_').slice(0, 200) }) } await wait(400) }
    await emit('done', {})
  }
  if (document.readyState === 'complete') go(); else addEventListener('load', go)
})()
