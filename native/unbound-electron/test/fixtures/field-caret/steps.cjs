'use strict';
// A text control's caret and selection by the pointer, as the page's scripts read them and as what is typed next finds
// them: { step: { value, where, events } }. Gone through by unbound-electron (main.cjs) and by Chromium 152, whose
// answers are chromium.json.
module.exports = async ({ js, down, up, move, key, text, sleep }) => {
  const out = {};
  const say = async (name, id = 'field', from = '') => (out[name] = await js(`state('${id}'${from})`));
  const set = (code) => js(`{ ${code} } state('field'); 0`);
  // (Each press far enough from the last in time to be a single one.)
  const press = async (x, y, presses = 1, shift = false) => {
    await sleep(550);
    await move(x, y);
    for (let n = 1; n <= presses; n++) {
      await down(x, y, n, shift);
      await up(x, y, n, shift);
    }
    await sleep(60);
  };
  const drag = async (from, to, y, end = y) => {
    await sleep(550);
    await move(from, y);
    await down(from, y);
    await move((from + to) / 2, (y + end) / 2);
    await move(to, end);
    await sleep(60);
  };
  const type = async (typed) => {
    await text(typed);
    await sleep(60);
  };
  const press2 = async (name, typed, x, y, id, ...more) => {
    await press(x, y, ...more);
    await say(name, id);
    await type(typed);
    await say(`${name}, then typed`, id);
  };
  const ROW = { field: 10, area: 30, wrapped: 90, faces: 150, secret: 170, mail: 190, free: 210, kept: 230, down: 250, focus: 270, up: 290, fixed: 310, off: 330, right: 350, long: 370, named: 390, part: 410, dot: 430, still: 450 };

  // A press, then typed there.
  await press2('pressed', 'X', 10, ROW.field, 'field');
  await press2('past the end', 'Y', 190, ROW.field, 'field');
  await key('Left');
  await sleep(40);
  await say('left by the keyboard');
  await press2('a word', 'W', 20, ROW.field, 'field', 2);
  await press2('three presses', 'V', 20, ROW.field, 'field', 3);

  // A drag, then typed or deleted.
  await set("$('field').value = 'abcdef ghi'; $('field').setSelectionRange(0, 0);");
  await sleep(60);
  await say('set by a script');
  await drag(1, 40, ROW.field);
  await say('dragging');
  await up(40, ROW.field);
  await sleep(60);
  await say('dragged');
  await type('Z');
  await say('dragged, then typed');
  await set("$('field').value = 'abcdef ghi';");
  await sleep(60);
  await say('set again');
  await drag(40, 1, ROW.field);
  await up(1, ROW.field);
  await sleep(60);
  await say('dragged back');
  await key('Backspace');
  await sleep(40);
  await say('dragged back, then deleted');
  await drag(5, 260, ROW.field, 400);
  await up(260, 400);
  await sleep(60);
  await say('dragged out of it');

  // A press in what is selected, a press with shift, words dragged over.
  await set("$('field').value = 'abcdef ghi'; $('field').setSelectionRange(1, 6);");
  await sleep(60);
  await say('some of it selected');
  await press2('pressed in the selection', 'S', 20, ROW.field, 'field');
  await set("$('field').value = 'abcdef ghi';");
  await press(10, ROW.field);
  await say('pressed once more');
  await press(40, ROW.field, 1, true);
  await say('pressed with shift');
  await press(3, ROW.field, 1, true);
  await say('pressed with shift before it');
  await type('T');
  await say('pressed with shift, then typed');
  for (const [name, x] of [['near its start', 20], ['near its end', 60]]) {
    await set("$('field').value = 'abcdef ghi'; $('field').focus(); $('field').setSelectionRange(1, 9);");
    await sleep(60);
    await press(x, ROW.field, 1, true);
    await say(`pressed with shift in the selection, ${name}`);
  }
  await set("$('field').value = 'abcdef ghi';");
  await press(20, ROW.field, 2);
  await press(75, ROW.field, 1, true);
  await say('a word, then pressed with shift');
  await js("$('field').setSelectionRange(0, 0); 0");
  await drag(20, 40, ROW.field);
  await up(40, ROW.field);
  await sleep(60);
  await say('some letters dragged over');
  await key('Left', true);
  await sleep(60);
  await say('dragged, then left with shift');
  await key('Right', true);
  await sleep(60);
  await say('and right with shift');
  await set("$('field').value = 'one two three';");
  await sleep(550);
  await move(40, ROW.field);
  await down(40, ROW.field, 1);
  await up(40, ROW.field, 1);
  await down(40, ROW.field, 2);
  await move(60, ROW.field);
  await move(75, ROW.field);
  await up(75, ROW.field, 2);
  await sleep(60);
  await say('a word, dragged to the next');
  await set("$('field').value = '';");
  await press2('empty', 'E', 50, ROW.field, 'field');

  // A text of several lines.
  await press2('the second line', 'V', 2, 50, 'area');
  await press2('below its text', 'B', 30, 75, 'area');
  await press2('past the end of a line', 'P', 190, ROW.area, 'area');
  await press2('a line', 'L', 20, ROW.area, 'area', 3);
  await press2('a wrapped line', 'M', 2, 110, 'wrapped');
  await press2('past the end of a wrapped line', 'N', 199, ROW.wrapped, 'wrapped');
  await press2('a word of a wrapped line', 'O', 50, 110, 'wrapped', 2);
  await set("$('wrapped').value = 'aaaa bbbb cccc dddd eeee ffff gggg hhhh';");
  await drag(2, 40, ROW.wrapped, 110);
  await up(40, 110);
  await sleep(60);
  await say('dragged over two lines', 'wrapped');
  await key('Backspace');
  await sleep(40);
  await say('dragged over two lines, then deleted', 'wrapped');

  // Characters of two units, the kinds of a field.
  await press2('between two faces', 'U', 35, ROW.faces, 'faces');
  await press2('past the faces', 'U', 190, ROW.faces, 'faces');
  await press2('a password', 'T', 12, ROW.secret, 'secret');
  await press2('a word of a password', 'T', 12, ROW.secret, 'secret', 2);
  await press2('an address', 'S', 1, ROW.mail, 'mail');
  await press2('text on the right', 'R', 199, ROW.right, 'right');
  await press2('before text on the right', 'R', 5, ROW.right, 'right');
  await press2('a long text', 'Q', 100, ROW.long, 'long');
  await key('End');
  await sleep(100);
  await say('its end', 'long');
  await press2('a long text at its end', 'Q', 100, ROW.long, 'long');
  await press2('readonly', 'R', 20, ROW.fixed, 'fixed');
  await press2('readonly, a word', 'R', 20, ROW.fixed, 'fixed', 2);
  await press2('disabled', 'D', 20, ROW.off, 'off');

  // An editing host.
  await press2('an editing host', 'X', 10, ROW.free, 'free');
  await press2('an editing host, past its end', 'Y', 190, ROW.free, 'free');
  await press2('an editing host, a word', 'W', 20, ROW.free, 'free', 2);
  await drag(1, 30, ROW.free);
  await up(30, ROW.free);
  await sleep(60);
  await say('an editing host, dragged', 'free');
  await key('Backspace');
  await sleep(40);
  await say('an editing host, dragged, then deleted', 'free');
  await js("$('free').textContent = 'abcdef ghi'; 0");
  await press(20, ROW.free);
  await press(40, ROW.free, 1, true);
  await say('an editing host, pressed with shift', 'free');
  await press(3, ROW.free, 1, true);
  await say('an editing host, pressed with shift before it', 'free');
  await js("getSelection().collapse($('free').firstChild, 0); 0");
  await drag(20, 40, ROW.free);
  await up(40, ROW.free);
  await sleep(60);
  await key('Left', true);
  await sleep(60);
  await say('an editing host, dragged, then left with shift', 'free');
  await press2('an editing host, pressed in the selection', 'S', 20, ROW.free, 'free');

  // Scripts that keep a press, or set the selection as they hear it.
  await press2('a press the page keeps', 'K', 20, ROW.kept, 'kept');
  await press2('set in mousedown', 'K', 10, ROW.down, 'down');
  await press2('selected in focus', 'K', 10, ROW.focus, 'focus');
  await press2('selected in focus, pressed again', 'K', 20, ROW.focus, 'focus');
  await press2('set in focus, pressed outside it', 'K', 60, ROW.part, 'part');
  await js("$('part').value = 'abcdef ghi'; $('part').setSelectionRange(0, 6); $('kept').focus(); $('part').setSelectionRange(0, 6); state('part'); 0");
  await press2('set in focus, pressed in what was selected', 'K', 45, ROW.part, 'part');
  await js("$('field').value = 'abcdef ghi'; $('field').setSelectionRange(0, 6); $('kept').focus(); state('field'); 0");
  await press2('not focused, pressed in its selection', 'K', 20, ROW.field, 'field');
  await press2('selectstart cancelled', 'K', 40, ROW.still, 'still');
  await press2('a caret set in focus', 'K', 60, ROW.dot, 'dot');
  await press2('set in mouseup', 'K', 40, ROW.up, 'up');
  await js("$('field').value = 'abcdef ghi'; $('field').setSelectionRange(3, 3); $('kept').focus(); state('field'); 0");
  await press2('its label pressed', 'K', 45, ROW.named, 'field');

  // The focus by a script or by Tab, no press.
  await js("$('field').blur(); $('field').setAttribute('value', 'fresh'); $('mail').focus(); 0");
  await js("{ const i = document.createElement('input'); i.id = 'made'; i.value = 'made'; i.style.cssText = 'position: absolute; left: 250px; top: 60px'; const j = i.cloneNode(); j.id = 'given'; j.setAttribute('value', 'given'); j.style.top = '90px'; const t = document.createElement('textarea'); t.id = 'told'; t.textContent = 'told'; t.style.cssText = 'position: absolute; left: 250px; top: 120px'; document.body.append(i, j, t); } 0");
  for (const id of ['made', 'given', 'told']) {
    await js(`$('${id}').focus(); 0`);
    await sleep(60);
    await say(`${id}, focused by a script`, id);
    await type('F');
    await say(`${id}, focused by a script, then typed`, id);
  }
  await js("$('made').focus(); state('made'); 0");
  await key('Tab');
  await sleep(60);
  await say('reached by Tab', 'given');
  await type('G');
  await say('reached by Tab, then typed', 'given');

  // A field of a page in an iframe.
  await press(260, 10);
  await say('in an iframe', 'field', ", $('inner').contentDocument");
  await type('R');
  await say('in an iframe, then typed', 'field', ", $('inner').contentDocument");
  return out;
};
