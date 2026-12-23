// Markup that asks for files and runs handlers, put into documents without a window by every way in. `fired` has the
// handlers that ran; each file asked for has the way in its path. The same script in Chromium gives what the test expects.
globalThis.fired = [];
const base = globalThis.base ?? '';
const markup = (way) => `<img src="${base}/${way}/img.png" onerror="fired.push('${way}')" onload="fired.push('${way}')"><img srcset="${base}/${way}/srcset.png 1x">
  <picture><source srcset="${base}/${way}/source.png"><img></picture><div style="background-image: url(${base}/${way}/style.png)"></div>
  <svg><image href="${base}/${way}/svg.png"/></svg><video src="${base}/${way}/video.mp4" poster="${base}/${way}/poster.png" autoplay></video><audio src="${base}/${way}/audio.mp3" autoplay></audio>
  <link rel="stylesheet" href="${base}/${way}/sheet.css"><link rel="preload" as="image" href="${base}/${way}/preload.png"><link rel="modulepreload" href="${base}/${way}/module.js">
  <iframe src="${base}/${way}/frame.html"></iframe><iframe srcdoc="<img src=${base}/${way}/srcdoc.png>"></iframe><object data="${base}/${way}/object.html"></object><embed src="${base}/${way}/embed.html">
  <input type="image" src="${base}/${way}/input.png"><style>@import "${base}/${way}/import.css";</style><script>fired.push('${way} script')</script><script src="${base}/${way}/script.js"></script>`;
const ways = {
  template(way) { const t = document.createElement('template'); t.innerHTML = markup(way); return t; },
  contents(way) { const t = document.createElement('template'), d = document.createElement('div'); t.content.append(d); d.innerHTML = markup(way); return t; },
  unsafe(way) { const t = document.createElement('template'); t.setHTMLUnsafe(markup(way)); return t; },
  adjacent(way) { const t = document.createElement('template'); t.innerHTML = '<i></i>'; t.content.firstChild.insertAdjacentHTML('afterend', markup(way)); return t; },
  range(way) { const t = document.createElement('template'), r = document.createRange(); r.selectNodeContents(t.content); t.content.append(r.createContextualFragment(markup(way))); return t; },
  written(way) { const d = document.createElement('div'); d.innerHTML = `<template>${markup(way)}</template>`; document.body.append(d); return d; },
  cloned(way) { const t = document.createElement('template'); t.innerHTML = markup(way); return [t.cloneNode(true), t.content.cloneNode(true)]; },
  attributes(way) {
    const t = document.createElement('template');
    t.innerHTML = '<img><iframe></iframe><video></video><i></i><link rel="stylesheet">';
    const [img, frame, video, i, link] = t.content.children;
    img.setAttribute('onerror', `fired.push('${way}')`);
    img.src = `${base}/${way}/img.png`; img.srcset = `${base}/${way}/srcset.png 1x`; frame.src = `${base}/${way}/frame.html`; video.src = `${base}/${way}/video.mp4`; video.poster = `${base}/${way}/poster.png`;
    i.style.backgroundImage = `url(${base}/${way}/style.png)`; link.href = `${base}/${way}/sheet.css`;
    return t;
  },
  parser(way) { return new DOMParser().parseFromString(markup(way), 'text/html'); },
  created(way) { const d = document.implementation.createHTMLDocument(''); d.body.innerHTML = markup(way); return d; },
  createdElement(way) { const d = document.implementation.createHTMLDocument(''), e = d.createElement('div'); e.innerHTML = markup(way); return e; },
};
globalThis.kept = Object.keys(ways).map((way) => { try { return ways[way](way); } catch (e) { fired.push(`${way} threw ${e.name}: ${e.message}`); return null; } });
// (The page's own, which does ask: what the server sees of it says that the test sees requests at all.)
{ const d = document.createElement('div'); d.innerHTML = '<img src="' + base + '/page/img.png" onerror="fired.push(\'page\')" onload="fired.push(\'page\')">'; kept.push(d); }
