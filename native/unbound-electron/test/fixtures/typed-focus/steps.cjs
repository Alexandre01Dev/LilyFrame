'use strict';
// What has the focus, and which control gets what is typed, however the focus moved: { step: { active, typed, events } }.
// Gone through by unbound-electron (main.cjs) and by Chromium 152, whose answers are chromium.json.
module.exports = async ({ js, down, up, move, key, text, sleep }) => {
  const out = {};
  const say = async (name) => (out[name] = await js('state()'));
  const type = async (typed) => {
    await text(typed);
    await sleep(60);
  };
  const press = async (x, y) => {
    await sleep(550);
    await move(x, y);
    await down(x, y);
    await up(x, y);
    await sleep(60);
  };
  const tab = async (back = false) => {
    await key('Tab', back);
    await sleep(60);
  };
  // What has the focus, then who has the letter typed.
  const typed = async (name, letter) => {
    await say(name);
    await type(letter);
    await say(`${name}, typed`);
  };
  // (What the page hides loses the focus at a frame, later than 60 ms on a busy machine.)
  const run = async (code) => {
    await js(`{ ${code} } 0`);
    await sleep(60);
    await js('new Promise((done) => { requestAnimationFrame(() => requestAnimationFrame(() => done(0))); setTimeout(() => done(0), 1000); })');
  };

  // Tab from one to the next, a letter typed in each, and back. (Not in the list: a letter chooses in it.)
  await press(150, 10);
  await typed('name', 'a');
  for (const id of ['pass', 'go', 'link', 'list', 'area', 'fixed', 'number', 'tick', 'free', 'kept', 'last']) {
    await tab();
    await (['list', 'number'].includes(id) ? say(id) : typed(id, 'b'));
  }
  for (const id of ['kept', 'free', 'tick', 'number', 'fixed', 'area', 'list', 'link', 'go', 'pass', 'name']) {
    await tab(true);
    await (['list', 'number'].includes(id) ? say(`back to ${id}`) : typed(`back to ${id}`, 'c'));
  }
  await tab(true);
  await typed('back to the first by its tabindex', 'd');
  await tab();
  await typed('on from it', 'e');

  // A key whose default action the page takes.
  await run('before = (e) => e.preventDefault();');
  await tab();
  await run('before = null;');
  await typed('Tab prevented', 'f');
  await run("before = (e) => { if (e.key === 'Tab') { e.preventDefault(); $('last').focus(); } };");
  await tab();
  await run('before = null;');
  await typed('Tab prevented, another focused', 'g');
  await run("$('name').focus(); before = (e) => { if (e.key === 'Tab') $('area').focus(); };");
  await say('name again');
  await tab();
  await run('before = null;');
  await typed('another focused, then Tab', 'h');
  await run("$('name').focus(); before = (e) => { if (e.key === 'i') $('pass').focus(); };");
  await say('name for a letter');
  await type('i');
  await run('before = null;');
  await say('a letter whose key moves the focus');
  await run("$('name').focus(); before = (e) => { if (e.key === 'j') { const i = document.createElement('input'); i.id = 'made'; document.body.append(i); i.focus(); } };");
  await say('name for another');
  await type('jk');
  await run('before = null;');
  await say('letters whose key makes a field');
  await tab(true);
  await typed('back from it', 'l');

  // The focus moved by a script, a press, a label; text and a button that take no letter.
  await run("$('name').focus();");
  await typed('focus()', 'm');
  await run("{ const s = document.createElement('style'); s.textContent = '#pass { color: #123 }'; document.head.append(s); } $('pass').focus();");
  await typed('focus() with a style sheet', 'n');
  await js("{ const s = document.createElement('style'); s.textContent = '#pass { color: #321 }'; document.head.append(s); } 0");
  await typed('a style sheet', 'o');
  await run("$('name').blur(); $('pass').blur();");
  await typed('blur()', 'p');
  await tab();
  await typed('Tab after blur()', 'q');
  await press(150, 10);
  await typed('pressed', 'r');
  await press(100, 265);
  await typed('a press the page takes', 's');
  await press(10, 285);
  await typed('its label', 't');
  await press(100, 50);
  await typed('a button', 'u');
  await press(150, 10);
  await say('name before plain text');
  await press(150, 305);
  await typed('plain text', 'v');
  await tab();
  await typed('Tab after plain text', 'w');

  // What had the focus taken out, disabled, hidden.
  const gone = async (name, code, id) => {
    await run(`{ const i = document.createElement('input'); i.id = '${id}'; i.value = '${id}'; $('pass').after(i); }`);
    await run(`$('${id}').focus();`);
    await typed(`${name}: before`, 'x');
    await run(code.replaceAll(/\bit\b/g, `$('${id}')`));
    await typed(name, 'y');
    await tab();
    await typed(`Tab after ${name}`, 'z');
  };
  await gone('taken out', 'it.remove();', 'out');
  await gone('disabled', 'it.disabled = true;', 'disabled');
  await gone('hidden', "it.style.display = 'none';", 'hidden');
  await gone('put elsewhere', "document.body.append(it);", 'moved');
  await gone('made read only', 'it.readOnly = true;', 'read');
  await gone('not visible', "it.style.visibility = 'hidden';", 'unseen');
  await gone('see-through', "it.style.opacity = '0';", 'clear');
  await gone('of no size', "it.style.cssText = 'width: 0; height: 0; padding: 0; border: 0';", 'small');
  // The same of what holds it.
  for (const [name, open, code, id] of [
    ['its parent hidden', '<section id="s1"></section>', "$('s1').style.display = 'none';", 's1'],
    ['its parent not visible', '<section id="s2"></section>', "$('s2').style.visibility = 'hidden';", 's2'],
    ['its parent inert', '<section id="s3"></section>', "$('s3').inert = true;", 's3'],
    ['its parent skipped', '<section id="s4"></section>', "$('s4').style.contentVisibility = 'hidden';", 's4'],
    ['its details closed', '<details id="s5" open><summary>sum</summary></details>', "$('s5').open = false;", 's5'],
  ]) {
    await run(`{ const d = document.createElement('div'); d.innerHTML = '${open}<br>'; const s = d.firstChild; $('pass').after(s); s.append(Object.assign(document.createElement('input'), { id: '${id}in', value: '${id}' })); $('${id}in').focus(); }`);
    await typed(`${name}: before`, 'x');
    await run(code);
    await typed(name, 'y');
    await run(`$('${id}').remove();`);
  }
  await run("$('name').focus(); $('hidden').focus();");
  await typed('focus() on a hidden one', 'A');
  await run("$('name').focus(); $('off').focus();");
  await typed('focus() on a disabled one', 'B');

  // A field in what opens with an animation, focused as it opens, keeps the focus until it is open and after.
  for (const [id, closed, how, open] of [
    ['fades', 'display: none; opacity: 0', 'animation: fades 200ms', "it.style.display = 'block';"],
    ['grows', 'display: none', 'animation: grows 200ms', "it.style.display = 'block';"],
    ['slides', 'height: 0; overflow: hidden; transition: height 200ms', '', "it.style.height = '40px';"],
    ['appears', 'visibility: hidden; opacity: 0; transition: visibility 200ms, opacity 200ms', '', "it.style.visibility = 'visible'; it.style.opacity = '1';"],
    ['leaves', 'transition: visibility 200ms, opacity 200ms', '', "it.style.visibility = 'hidden'; it.style.opacity = '0';"],
  ]) {
    await run(`{ const s = document.createElement('section'); s.id = '${id}'; s.style.cssText = '${closed}; ${how}'; s.innerHTML = '<input id="${id}in" value="${id}">'; $('pass').after(s); $('name').focus(); }`);
    await say(`${id}: before`);
    await js(`{ ${open.replaceAll(/\bit\b/g, `$('${id}')`)} $('${id}in').focus(); } 0`);
    out[`${id}: at once`] = await js('state()');
    await sleep(350);
    await run(`if (document.activeElement.id === 'name') $('${id}in').focus();`);
    await typed(`${id}: open`, 'x');
    await run(`$('${id}').remove();`);
  }
  await run("{ const d = document.createElement('dialog'); d.id = 'modal'; d.style.animation = 'grows 200ms'; d.innerHTML = '<button id=close>close</button><input id=modalin autofocus value=modal>'; document.body.append(d); d.showModal(); }");
  await sleep(350);
  await typed('a dialog that grows', 'x');
  await run("$('modal').close();");
  await sleep(60);
  await typed('that dialog closed', 'y');
  await run("$('modal').remove();");

  // Keys that move nothing.
  await key('Tab', false, ['control']);
  await sleep(60);
  await typed('Control and Tab', 'C');
  await key('Tab', false, ['meta']);
  await sleep(60);
  await typed('Command and Tab', 'D');

  // In an iframe.
  const within = async (name) => {
    await js("inside = ''; $('inner').contentWindow.postMessage('', '*'); 0");
    for (let i = 0; i < 100 && (await js('inside')) === ''; i++) await sleep(20);
    out[name] = { inside: await js('inside'), ...(await js('state()')) };
  };
  await press(400, 10);
  await within('in an iframe');
  await type('E');
  await within('in an iframe, typed');
  await tab();
  await within('Tab in an iframe');
  await type('F');
  await within('Tab in an iframe, typed');
  await tab(true);
  await type('G');
  await within('back in an iframe, typed');
  await run("$('name').focus();");
  await type('H');
  await within('focus() around the iframe, typed');
  return out;
};
