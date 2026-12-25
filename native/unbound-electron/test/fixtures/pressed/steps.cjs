'use strict';
// What `:active` finds in each event of a press and between them: { step: { now, heard } }. Gone through by unbound-electron
// (main.cjs) and by Chromium 152, whose answers are chromium.json.
module.exports = async ({ js, down, up, move, sleep }) => {
  const out = {};
  const say = async (name) => (out[name] = await js('state()'));
  const at = { text: 10, button: 30, disabled: 50, label: 70, box: 90, link: 110, field: 130, shadow: 170 };
  for (const [name, y] of Object.entries(at)) {
    await move(30, y);
    await sleep(40);
    await down(30, y);
    await sleep(60);
    await say(`${name} down`);
    await up(30, y);
    await sleep(60);
    await say(`${name} up`);
  }

  // The pointer gone elsewhere meanwhile.
  await move(30, 30);
  await down(30, 30);
  await sleep(40);
  await move(30, 150);
  await sleep(60);
  await say('moved off');
  await move(30, 30);
  await sleep(60);
  await say('back on it');
  await move(30, 150);
  await up(30, 150);
  await sleep(60);
  await say('let go elsewhere');

  // What is pressed taken out; a press the page takes.
  await move(30, 10);
  await down(30, 10);
  await sleep(40);
  // (Not asked between the two: Chromium's own answer changes from one run to the next.)
  await js('d.remove(); 0');
  await sleep(40);
  await up(30, 10);
  await sleep(40);
  await say('taken out, then let go');
  await js("addEventListener('mousedown', (e) => e.preventDefault(), { once: true }); 0");
  await move(30, 10);
  await down(30, 10);
  await sleep(60);
  await say('prevented');
  await up(30, 10);
  await sleep(40);
  await say('prevented, let go');
  return out;
};
