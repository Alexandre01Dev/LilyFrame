// What a noscript's content is (1 an element, 3 a text) by where its markup is parsed. The same script in Chromium gives
// what the test expects.
(() => {
  const markup = '<noscript><p>x</p></noscript>', said = [];
  const say = (what, parent) => said.push(`${what} ${(parent.localName === 'noscript' ? parent : parent.querySelector('noscript')).firstChild.nodeType}`);
  const make = (name) => document.createElement(name);
  const page = make('div'), template = make('template');
  document.body.append(page);
  template.innerHTML = markup;
  say('template', template.content);
  page.innerHTML = markup;
  say('element', page);
  page.innerHTML = `<template>${markup}</template>`;
  say('template in markup', page.firstChild.content);
  const inside = make('div');
  template.content.replaceChildren(inside);
  inside.innerHTML = markup;
  say('in contents', inside);
  const other = new DOMParser().parseFromString('<body>', 'text/html');
  other.body.innerHTML = markup;
  say('other document', other.body);
  template.content.replaceChildren(make('i'));
  template.content.firstChild.outerHTML = markup;
  say('outer', template.content);
  template.content.replaceChildren(make('i'));
  template.content.firstChild.insertAdjacentHTML('beforeend', markup);
  say('adjacent', template.content);
  page.replaceChildren(template);
  template.insertAdjacentHTML('afterend', markup);
  say('around the template', page.lastChild);
  const range = document.createRange();
  range.selectNodeContents(template.content);
  say('range', range.createContextualFragment(markup));
  template.setHTMLUnsafe(markup);
  say('unsafe', template.content);
  const host = make('div');
  template.content.replaceChildren(host);
  host.attachShadow({ mode: 'open' }).innerHTML = markup;
  say('shadow in contents', host.shadowRoot);
  page.append(inside);
  inside.innerHTML = markup;
  say('moved out', inside);
  return said.join(', ');
})()
