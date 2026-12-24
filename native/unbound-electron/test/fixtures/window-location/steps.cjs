'use strict';
// `window.location` written every way a page does, by its own classic scripts, and what the property is: gone through by
// unbound-electron (main.cjs) and by Chromium 152, whose answers are chromium.json.
const WAYS = [
  "window.location = '#A'",
  "location = '#A'",
  "self.location = '#A'",
  "globalThis.location = '#A'",
  "document.location = '#A'",
  "var location = '#A'",
  "'use strict'; window.location = '#A'",
  "Reflect.set(window, 'location', '#A')",
  "window.location = { toString: () => '#A' }",
  "window.location = new URL('#A', location.href)",
  "location.href = '#A'",
  "location.assign('#A')",
];
const named = (code) => `(() => { try { return String(${code}) } catch (e) { return e.name } })()`;

module.exports = async ({ js, sleep }) => {
  const out = {};
  for (const [n, way] of WAYS.entries()) {
    await js("document.location.replace('#none'); 0");
    await sleep(40);
    const code = way.replace('#A', `#a${n}`);
    await js(`{ const t = document.createElement('script'); t.textContent = ${JSON.stringify(code)}; document.head.append(t); } 0`);
    await sleep(60);
    out[way] = {
      goes: (await js('document.location.hash')) === `#a${n}`,
      stays: await js("Object.prototype.toString.call(window.location) + ' ' + (window.location === document.location)"),
    };
  }
  out.property = {
    is: await js("JSON.stringify((({ get, set, ...d }) => [get?.name, set?.name, d])(Object.getOwnPropertyDescriptor(window, 'location')))"),
    deleted: await js(named('delete window.location')),
    defined: await js(named("Object.defineProperty(window, 'location', { value: 1 })")),
    'no address': await js(named("window.location = 'http://['")),
    'a symbol': await js(named('window.location = Symbol()')),
    'in an iframe': await js(named("(({ get, set, configurable }) => [typeof get, typeof set, configurable])(Object.getOwnPropertyDescriptor(document.getElementById('inner').contentWindow, 'location'))")),
  };
  return out;
};
