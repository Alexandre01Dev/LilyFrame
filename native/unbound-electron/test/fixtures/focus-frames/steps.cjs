'use strict';
// Tab, presses and scripts that take the focus into the pages of iframes and out of them: after each step, of the page and
// of each iframe's page that changed, what has the focus, the fields' values and what was heard.
module.exports = async ({ js, down, up, move, key, text, sleep }) => {
  const out = {};
  const say = async (name) => { await js('ask(); 0'); await sleep(90); const s = await js('state()'), was = say.was || {}; out[name] = Object.fromEntries(Object.entries(s).filter(([k, v]) => k === 'top' || v !== was[k])); say.was = s; };
  const tab = async (back) => { await key('Tab', back); await sleep(70); };
  const press = async (x, y) => { await sleep(550); await move(x, y); await down(x, y); await up(x, y); await sleep(70); };
  // (Whether the window has heard `focus` by now, as its page was shown, is Chromium's haste: not asked.)
  await js('heard.length = 0; 0'); await say('at first');
  // Past the page's last thing to stop at, Chromium gives the focus to its own toolbar and has it back at the next Tab; a
  // window without one goes round.
  const round = async (back, typed) => { await tab(back); if (await js('!document.hasFocus()')) await tab(back); await js('heard.length = 0; 0'); await text(typed); await say(back ? 'round, back' : 'round'); };
  await press(150, 10);
  await say('pressed');
  for (let i = 1; i <= 10; i++) { await tab(false); await text(String(i % 10)); await say(`on ${i}`); }
  await round(false, '2'); await tab(false); await text('3'); await say('on again');
  await js("$('c').focus(); 0"); await say('c');
  for (let i = 1; i <= 10; i++) { await tab(true); await text('abcdefghijklmnop'[i]); await say(`back ${i}`); }
  await round(true, 'm'); await tab(true); await text('n'); await say('back again');
  await press(50, 30); await say('pressed in the first'); await tab(true); await say('back out of it');
  await press(50, 65); await say('its own body pressed'); await tab(false); await say('on from its body');
  await js("$('first').contentWindow.postMessage('y.focus()', '*'); 0"); await sleep(250); await say('y focused by its page'); await tab(false); await say('on from y');
  await js("$('third').focus(); 0"); await say('the third focused'); await tab(false); await say('on into it'); await tab(true); await say('back from it');
  await js("$('never').focus(); 0"); await say('the one Tab passes, focused'); await tab(false); await say('on into that'); await tab(false); await say('on from that');
  await js("$('b').focus(); 0"); await say('b focused'); await text('Q'); await say('typed');
  await js("$('first').contentWindow.postMessage('x.focus()', '*'); 0"); for (let i = 0; i < 60 && await js("document.activeElement.id !== 'first'"); i++) await sleep(50);
  await js("$('first').remove(); 0"); await sleep(250); await say('the first taken out'); await tab(false); await say('on from there');
  return out;
};
