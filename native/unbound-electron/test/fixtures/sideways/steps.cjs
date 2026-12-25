'use strict';
// A window scrolled sideways: where its things are for a script, and what a press or a drag in it finds, in its fields, its
// editing hosts, its text, a box that scrolls, what is fixed and an iframe. Gone through by unbound-electron (main.cjs) and
// by Chromium 152, whose answers are chromium.json.
module.exports = async ({ js, down, up, move, text, sleep }) => {
  const out = {};
  const say = async (name, id) => (out[name] = await js(`state('${id}')`));
  const press = async (x, y, presses = 1) => {
    await sleep(550);
    await move(x, y);
    for (let n = 1; n <= presses; n++) {
      await down(x, y, n);
      await up(x, y, n);
    }
    await sleep(80);
  };
  const drag = async (from, to, y) => {
    await sleep(550);
    await move(from, y);
    await down(from, y);
    await move((from + to) / 2, y);
    await move(to, y);
    await up(to, y);
    await sleep(80);
  };
  const at = (x) => 10 + x * 6 + 2;
  for (const x of [1000, 900]) {
    await js(`document.activeElement.blur(); scrollTo(${x}, 500); box.scrollLeft = 30`);
    await sleep(200);
    const dx = 1000 - x;
    const step = async (name, id, does) => { await does(); await say(`${name}, at ${x}`, id); };
    out[`boxes, at ${x}`] = await js(`[field, words, inside, turned, stays, frame].map((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y].join(); }).join(' ')`);
    out[`a word's box, at ${x}`] = await js(`[words, inside, host, turned, stays2].map((e) => { const r = document.createRange(); r.setStart(e.firstChild, 2); r.setEnd(e.firstChild, 4); const b = r.getBoundingClientRect(); return [Math.round(b.x), Math.round(b.width), b.y].join(); }).join(' ')`);
    out[`from a point, at ${x}`] = await js(`[[${at(7) + dx}, 120], [${at(7) + dx}, 150], [${at(3) + dx}, 180], [${at(9) + dx}, 220], [${250 + 5 * 6 + 2}, 50]].map(([x, y]) => { const c = document.caretRangeFromPoint(x, y); return document.elementFromPoint(x, y).id + ' ' + (c && c.startOffset); }).join(', ')`);
    out[`observed, at ${x}`] = await js(`[...near].map((n) => n.join(' ')).join(', ')`);
    await step('a field', 'field', () => press(at(7) + dx, 20));
    await step('a field, dragged', 'field', () => drag(at(3) + dx, at(11) + dx, 20));
    await step('a word of a field', 'field', () => press(at(7) + dx, 20, 2));
    await step('an area', 'area', () => press(at(5) + dx, 70));
    await step('an editing host', 'host', () => press(at(9) + dx, 120));
    await step('an editing host, dragged', 'host', () => drag(at(2) + dx, at(8) + dx, 120));
    await step('a word', 'words', () => press(at(5) + dx, 150, 2));
    await step('words, dragged', 'words', () => drag(at(1) + dx, at(13) + dx, 150));
    await step('a word of a box that scrolls', 'inside', () => press(at(1) + dx, 180, 2));
    await step('a word moved', 'turned', () => press(at(8) + dx, 220, 2));
    await step('a slider', 'range', () => press(110 + dx, 250));
    await step('a fixed field', 'stays', () => press(250 + 7 * 6 + 2, 20));
    await step('a fixed word', 'stays2', () => press(250 + 7 * 6 + 2, 50, 2));
    await step("an iframe's field", 'none', () => press(at(1) + 10 + 5 * 6 + dx, 280));
    await step("an iframe's word", 'none', () => press(at(1) + 10 + 5 * 6 + dx, 310, 2));
  }
  return out;
};
