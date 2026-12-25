// What becomes of the scripts that a page's own markup has in a <template> (tests.rs's TEMPLATE_SCRIPTS): the page was read,
// `ran` holds what has run. One line for each step; Chromium 152's are in template_scripts.txt.
(async () => {
  const lines = [], wait = () => new Promise((r) => setTimeout(r, 200));
  // (A module's file runs once in a page, however many scripts name it, and an inline module later than its insertion: no
  // matter of templates, so `m.js` is told of its first time only, and `at once` of the scripts that are no modules.)
  const told = new Set(), step = async (what) => { await wait(); lines.push(`${what}: ${ran.splice(0).filter((n) => n !== 'm.js' || !told.has(n) && told.add(n)).sort().join(', ') || 'nothing'}`); };
  const t = document.getElementById('t'), scripts = (root) => [...root.querySelectorAll('script')];
  await step('the page read');
  lines.push(`async: ${scripts(t.content).map((s) => s.async).join(' ')}; outside: ${scripts(document.body).slice(0, 2).map((s) => s.async).join(' ')}`);
  lines.push(`import of a name only its import map has: ${await import('mapped').then(() => 'found', (e) => e.name)}`);
  const copy = document.importNode(t.content, true);
  lines.push(`async in a copy: ${scripts(copy).map((s) => s.async).join(' ')}`);
  document.body.append(copy);
  lines.push(`at once: ${ran.filter((n) => n !== 'module').join(', ') || 'nothing'}`); ran.splice(0, ran.length, ...ran.filter((n) => n === 'module'));
  await step('a copy put in');
  document.body.append(document.importNode(t.content, true));
  await step('another');
  const inner = t.content.querySelector('template');
  document.body.append(inner.content.cloneNode(true));
  await step("a copy of the inner template's");
  document.body.append(t.content);
  await step('the contents themselves');
  document.body.append(...scripts(document.body).filter((s) => s.type !== 'importmap'));
  await step('all of them moved again');
  return lines.join('\n');
})()
