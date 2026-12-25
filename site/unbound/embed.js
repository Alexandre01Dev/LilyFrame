// Unbound Browser held by another page: on the screen of a computer, in a card.
//
//   import { browser } from '../unbound/embed.js'
//   const b = browser(document.querySelector('iframe'), { lang: 'en' })
//   await b.ready       its first page is drawn
//   b.pause()           nothing runs in it any more; its picture stays
//   b.resume()          it goes on from there
//   b.busy              a menu, the relief or all the pages are open: Escape closes them first
//
// It fills the frame from edge to edge, whatever the size and the transformation of the frame. Same origin only: it reads the
// pages that it shows. The messages behind it: {unbound:'pause'}, {unbound:'resume'}, {unbound:'ready?'} in, {unbound:'ready'} out.
export function browser(frame, { lang = document.documentElement.lang } = {}) {
  const at = new URL(`./?alone&lang=${lang === 'fr' ? 'fr' : 'en'}`, import.meta.url).href;
  const say = (word) => frame.contentWindow?.postMessage({ unbound: word }, '*');
  let paused = false;
  const ready = new Promise((done) => {
    addEventListener('message', function hear({ source, data }) {
      if (source !== frame.contentWindow || data?.unbound !== 'ready') return;
      removeEventListener('message', hear);
      if (paused) say('pause'); // (asked before there was anybody to hear it)
      done();
    });
  });
  if (frame.src === at) say('ready?'); else frame.src = at;
  return {
    ready,
    pause() { paused = true; say('pause'); },
    resume() { paused = false; say('resume'); },
    get busy() { try { return !!frame.contentDocument.querySelector('#poste').matches('.penche, .cartes, :has(.dessus.vue)'); } catch { return false; } },
  };
}
