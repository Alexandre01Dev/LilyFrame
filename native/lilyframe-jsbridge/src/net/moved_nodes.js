// What nodes that go between the page and a template's contents ask for, and the events they have. `base`: where
// the files are, the page's origin or another. The same script in Chromium gives what the test expects.
(async (base) => {
  const said = [], wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const make = (name) => document.createElement(name), T = (html) => { const t = make('template'); t.innerHTML = html; return t; };
  const heard = new Map(), hear = (name, e) => { heard.set(name, []); for (const type of ['load', 'error']) e.addEventListener(type, () => heard.get(name).push(type)); return e; };
  const say = (when, name, e) => said.push(`${name} ${when}: ${heard.get(name).join('+') || 'none'}${e.localName === 'img' ? ` ${e.complete} ${e.naturalWidth}` : ''}`);
  const cases = {
    async loading(name) { const e = hear(name, make('img')), t = T(''); e.src = `${base}/${name}.png?slow`; await wait(50); t.content.append(e); await wait(700); say('in', name, e); document.body.append(e); await wait(700); say('out', name, e); },
    async loaded(name) { const e = hear(name, make('img')), t = T(''); e.src = `${base}/${name}.png`; await wait(500); say('first', name, e); t.content.append(e); await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); },
    async parsed(name) { const t = T(`<img src="${base}/${name}.png">`), e = hear(name, t.content.firstChild); await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); },
    async cloned(name) { const t = T(`<img src="${base}/${name}.png">`), c = t.content.cloneNode(true), e = hear(name, c.firstChild); await wait(300); say('in', name, e); document.body.append(c); await wait(500); say('out', name, e); },
    async imported(name) { const c = document.importNode(T(`<img src="${base}/${name}.png">`).content, true), e = hear(name, c.firstChild); await wait(500); say('not put in', name, e); document.body.append(c); await wait(300); say('put in', name, e); },
    async adopted(name) { const e = hear(name, document.adoptNode(T(`<img src="${base}/${name}.png">`).content.firstChild)); await wait(500); say('not put in', name, e); document.body.append(e); await wait(300); say('put in', name, e); },
    async copied(name) { const first = hear('first', make('img')); first.src = `${base}/${name}.png`; await wait(400); const e = hear(name, first.cloneNode()); await wait(400); say('not put in', name, e); document.body.append(e); await wait(300); say('put in', name, e); },
    async set(name) { const t = T('<img>'), e = hear(name, t.content.firstChild); e.src = `${base}/${name}.png`; await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); },
    async srcset(name) { const t = T(`<img srcset="${base}/${name}.png 1x">`), e = hear(name, t.content.firstChild); await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); },
    async documentParsed(name) { const e = hear(name, new DOMParser().parseFromString(`<img src="${base}/${name}.png">`, 'text/html').body.firstChild); await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); },
    async frame(name) { const t = T(`<iframe src="${base}/${name}.html"></iframe>`), e = hear(name, t.content.firstChild); await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); t.content.append(e); await wait(300); say('in again', name, e); },
    async sheet(name) { const t = T(`<link rel=stylesheet href="${base}/${name}.css">`), e = hear(name, t.content.firstChild); await wait(300); say('in', name, e); document.body.append(e); await wait(500); say('out', name, e); },
  };
  await Promise.all(Object.keys(cases).map((name) => cases[name](name).catch((e) => said.push(`${name} threw ${e.message}`))));
  return said.sort().join('\n');
})
