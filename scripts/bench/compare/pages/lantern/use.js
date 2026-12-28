// The fixed use the measures are taken after, the same in every engine: only when the page is opened at #use, or by bench.mjs.
// Twenty seconds after the start: search as one types, the conversation to its top and back, the pictures opened and
// closed three times, the theme changed. The page's title says when it begins and when it is over.
if (location.hash === '#use' || globalThis.__bench?.use) setTimeout(async () => {
  const wait = ms => new Promise(r => setTimeout(r, ms)), $ = id => document.getElementById(id), t0 = Date.now()
  document.title = 'Lantern: in use'
  const type = async text => { $('search').value = text; $('search').dispatchEvent(new Event('input', { bubbles: true })); await wait(120) }
  for (let i = 1; i <= 7; i++) await type('lantern'.slice(0, i))
  await wait(600); await type(''); await wait(400)
  const s = $('scroller'); let still = 0, steps = 0
  for (const way of [-1, 1]) for (still = 0; still < 8 && steps < 4000; steps++) { const was = s.scrollTop; s.scrollTop += way * 500; await wait(16); still = way < 0 ? (s.scrollTop <= 0 ? still + 1 : 0) : (s.scrollTop + s.clientHeight >= s.scrollHeight - 2 && s.scrollTop === was ? still + 1 : 0) }
  for (let i = 0; i < 3; i++) { $('open-gallery').click(); await wait(900); document.querySelector('#gallery [data-close]').click(); await wait(300) }
  $('theme').click(); await wait(300)
  document.title = `Lantern: used, ${steps} steps, ${Date.now() - t0} ms, ${document.querySelectorAll('.message').length} messages in the page`; console.log(document.title)
}, 20000)
