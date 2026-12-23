// Media elements in documents without a window, going into one and coming out: what they say of their source, its error,
// the events of their loads. A function of the files' base; the same in Chromium 152 gives inert_media.txt.
async (base) => {
  const out = [], heard = new Map(), wait = () => new Promise((r) => setTimeout(r, 250));
  const watch = (e, name = '', to = []) => { heard.set(e, to); for (const kind of ['emptied', 'loadstart', 'abort', 'error']) e.addEventListener(kind, () => to.push(name + kind)); return e; };
  const say = (what, e) => {
    out.push(`${what}: ${['empty', 'asked', 'asked', 'no source'][e.networkState]}, ${e.error ? `${e.error.code} ${e.error.message}` : 'no error'}, ${e.currentSrc === '' || e.currentSrc.startsWith('blob:') ? '-' : new URL(e.currentSrc).pathname}, ${heard.get(e).join(' ') || 'none'}`);
    heard.get(e).length = 0;
  };
  const contents = () => document.createElement('template').content;
  const audio = (parent) => { const e = watch(parent.ownerDocument.createElement('audio')); parent.append(e); return e; };
  let a = audio(contents());
  a.src = base + '/set.wav'; say('set in a template', a); await wait(); say('later', a);
  a.load(); await wait(); say('load()', a);
  await a.play().catch((e) => out.push(`play(): ${e.name}: ${e.message}`)); say('play()', a);
  document.body.append(a); await wait(); say('out', a);
  a.src = base + '/set_out.wav'; await wait(); say('set out', a);
  for (const [what, doc] of [['made', document.implementation.createHTMLDocument('')], ['parsed', new DOMParser().parseFromString('', 'text/html')]]) {
    a = watch(doc.createElement('audio')); a.src = `${base}/${what}.wav`; await wait(); say(`of a document ${what}`, a);
    doc.body.append(a); await wait(); say('in its tree', a);
    document.body.append(a); await wait(); say('out', a);
    doc.body.innerHTML = `<audio src="${base}/${what}_written.wav" autoplay></audio><audio autoplay><source src="${base}/${what}_source.wav"></audio><video src="${base}/${what}.mp4"></video>`;
    const all = [...doc.body.children].map((e) => watch(e)); await wait(); all.forEach((e) => say(`written, ${e.localName}`, e));
  }
  const c = document.implementation.createHTMLDocument('').body; a = audio(c);
  for (const name of ['first', 'second']) { const s = c.ownerDocument.createElement('source'); watch(s, name + ' ', heard.get(a)); s.src = `${base}/${name}.wav`; a.append(s); }
  await wait(); say('sources in a document made', a); document.body.append(a); await wait(); say('out', a);
  a = audio(contents()); a.src = URL.createObjectURL(new Blob([new Uint8Array(9)], { type: 'audio/wav' })); await wait(); say('a blob in a template', a);
  a = audio(document.body); a.src = base + '/page.wav'; await wait(); say('of the page', a);
  contents().append(a); say('in', a); await wait(); say('later', a); document.body.append(a); await wait(); say('out', a);
  a = watch(document.createElement('audio')); a.src = base + '/just_set.wav'; contents().append(a); await wait(); say('just set, then in', a);
  a = watch(document.createElement('audio')); a.preload = 'none'; a.src = base + '/none.wav'; await wait(); say('not to be loaded yet', a); contents().append(a); await wait(); say('in', a);
  a = audio(contents()); document.body.append(a); await wait(); say('without a source, in and out', a); a.src = base + '/late.wav'; await wait(); say('set then', a);
  return out.join('\n');
}
