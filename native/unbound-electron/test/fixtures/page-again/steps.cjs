'use strict';
// What the user is in the middle of when the page is compiled again whole (`again`): each step by real input, then the
// page changed, then the input goes on. `hands`: js, down, up, move, key, text, wheel, sleep, by the browser it runs in.
module.exports = async ({ js, down, up, move, key, text, wheel, sleep }) => {
  const out = {};
  const say = async (name) => (out[name] = await js('state()'));
  const click = async (x, y) => {
    await move(x, y);
    await down(x, y);
    await up(x, y);
    await sleep(60);
  };
  const again = async () => {
    await js('again()');
    await sleep(120);
  };

  await click(50, 10);
  await text('ab');
  await again();
  await say('typed');
  await text('c');
  await sleep(60);
  await say('typed on');
  await key('Left');
  await again();
  await text('d');
  await sleep(60);
  await say('typed at the caret');
  await key('Backspace');
  await again();
  await key('Backspace');
  await sleep(60);
  await say('deleted');

  await click(50, 40);
  await text('one two');
  await again();
  await text(' three');
  await sleep(60);
  await say('typed in an area');
  await js("area.value = 'line\\n'.repeat(9); area.scrollTop = 50; box.scrollTop = 100; wide.scrollLeft = 120; 0");
  await sleep(120);
  await say('scrolled by a script');
  await again();
  await say('scrolled by a script, again');
  await js("again(); box.scrollTop = 40; again(); 0");
  await sleep(120);
  await say('scrolled between two');
  await js('box.scrollTop = 0; area.scrollTop = 0; 0');
  await sleep(120);
  await js('state(); 0');

  await move(50, 100);
  await wheel(50, 100, 40);
  await sleep(400);
  await again();
  await say('a box rolled');
  await wheel(50, 100, 40);
  await sleep(20);
  await js('again()');
  await sleep(400);
  await say('rolled as the page changes');

  await move(50, 150);
  await sleep(60);
  await again();
  await say('over a button');
  await down(50, 150);
  await sleep(60);
  await again();
  await say('pressed');
  await up(50, 150);
  await sleep(60);
  await say('let go');

  await move(5, 170);
  await down(5, 170);
  await move(60, 170);
  await sleep(60);
  await again();
  await say('selecting');
  await move(120, 170);
  await sleep(60);
  await up(120, 170);
  await sleep(60);
  await again();
  await say('selected');

  await click(50, 190);
  await text('xy');
  await sleep(60);
  await again();
  await text('z');
  await sleep(60);
  await say('edited');

  await move(5, 210);
  await down(5, 210);
  await move(60, 210);
  await sleep(60);
  await again();
  await move(150, 210);
  await sleep(60);
  await up(150, 210);
  await sleep(60);
  await again();
  await say('slid');

  // (A drag in an iframe, its page the pointer's until the release, whichever way the page around changes.)
  // (What it says of it comes by a message, after a while on a machine with much to do: at a load of 80, 60 ms were not enough.)
  const heard = async (type) => {
    for (let n = 0; n < 100 && !(await js(`heard.some((said) => said.startsWith('${type}'))`)); n++) await sleep(20);
    await sleep(20);
  };
  for (const [name, change] of [['compiled again', 'again()'], ['changed in place', 'more()']]) {
    await move(310, 20);
    await down(310, 20);
    await heard('mousedown');
    await js(`state(); ${change}; 0`);
    await sleep(120);
    await move(240, 120);
    await sleep(60);
    await up(240, 120);
    await heard('mouseup');
    await say(`dragged in an iframe, the page ${name}`);
  }

  await js('scrollTo(70, 0); 0');
  await sleep(120);
  await move(400, 100);
  await wheel(400, 100, 100);
  await sleep(20);
  await js('again()');
  await sleep(500);
  await again();
  await say('the window rolled');
  return out;
};
