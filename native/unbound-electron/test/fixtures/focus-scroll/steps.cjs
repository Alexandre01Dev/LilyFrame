'use strict';
// Where the page is once something took the focus, by a script and by Tab: `x,y` of the window, then the scroll of the two
// boxes where one of them moved. The window is 500 by 400.

module.exports = async ({ sleep, js, down, up, key, text }) => {
  const said = {};
  const at = () => js('[scrollX, scrollY].join() + (box.scrollTop || cut.scrollTop ? " " + box.scrollTop + "," + cut.scrollTop : "")');
  const from = async (y, x = 0) => {
    await js(`document.activeElement.blur(); box.scrollTop = 0; cut.scrollTop = 0; scrollTo(${x}, ${y})`);
    await sleep(40);
  };
  // What a script reads right after focus(), then a little later.
  const focus = async (step, id, options = '') => {
    const now = await js(`${id}.focus(${options}); [scrollX, scrollY].join() + (box.scrollTop || cut.scrollTop ? " " + box.scrollTop + "," + cut.scrollTop : "")`);
    await sleep(60);
    const later = await at();
    said[step] = now === later ? now : `${now}, then ${later}`;
  };
  const all = ['first', 'boxed', 'boxed2', 'clipped', 'near', 'far', 'block', 'button', 'link', 'area', 'edit', 'tall', 'wide', 'margin', 'fixed', 'last'];
  for (const id of all) { await from(0); await focus(`${id}, from the top`, id); }
  for (const id of all) { await from(8600); await focus(`${id}, from the end`, id); }
  for (const id of ['far', 'block', 'button', 'area']) {
    const top = await js(`${id}.offsetTop`);
    await from(top - 100); await focus(`${id}, in view`, id);
    await from(top + 10); await focus(`${id}, cut at the top`, id);
    await from(top - 390); await focus(`${id}, cut at the bottom`, id);
    await from(top - 401); await focus(`${id}, just under`, id);
    await from(top + 1200); await focus(`${id}, far above`, id);
  }
  await from(5400); await focus('tall, in the middle of it', 'tall');
  await from(4800); await focus('tall, its top in view', 'tall');
  await from(0); await focus('preventScroll', 'far', '{ preventScroll: true }');
  await focus('and again without', 'far');
  await from(0); await js('far.focus(); scrollTo(0, 0)'); await focus('it has the focus already', 'far');
  await from(0); await js('far.select()'); await sleep(40); said['select()'] = await at();
  await from(0); await js('far.setSelectionRange(0, 0)'); await sleep(40); said['setSelectionRange()'] = await at();
  await from(0);
  await js(`window.heard = 'nothing'; far.addEventListener('focus', () => { heard = scrollX + ',' + scrollY; }, { once: true }); far.focus()`);
  await sleep(60);
  said['in its focus event'] = await js('heard');
  await from(0); await js('document.documentElement.style.scrollBehavior = "smooth"');
  await js('far.focus()'); await sleep(1500); said['a page that scrolls smoothly'] = await at();
  await js('document.documentElement.style.scrollBehavior = ""');
  await js('document.documentElement.style.scrollPadding = "50px"'); await from(0); await focus('a scroll padding', 'far');
  await js('document.documentElement.style.scrollPadding = ""');
  // By a press: on a field cut by the window's edge, on the label of a field out of view.
  const press = async (x, y) => { await down(x, y); await up(x, y); await sleep(60); };
  for (const id of ['far', 'button', 'tall']) {
    const top = await js(`${id}.offsetTop`);
    await from(top + 10); await press(50, 5);
    said[`${id}, cut, pressed`] = `${await js('document.activeElement.id')} ${await at()}`;
  }
  await from(0); await press(20, 260);
  said['a label pressed'] = `${await js('document.activeElement.id')} ${await at()}`;
  // By a dialog or a popover that opens, or closes and gives the focus back.
  const run = async (step, code) => {
    await js(code);
    await sleep(60);
    said[step] = `${await js('document.activeElement.id || document.activeElement.localName')} ${await at()}`;
  };
  await from(0); await run('dialog.show()', 'dialog.show()');
  await run('dialog.close()', 'dialog.close()');
  await from(0); await run('dialog.showModal()', 'dialog.showModal()');
  await run('and closed', 'dialog.close()');
  await run('showModal() from a field', 'far.focus(); dialog.showModal(); scrollTo(0, 0)');
  await run('and closed, back to the field', 'dialog.close()');
  await from(0); await run('showPopover()', 'popover.showPopover()');
  await run('hidePopover()', 'popover.hidePopover()');
  await run('showPopover() from a field', 'far.focus(); popover.showPopover(); scrollTo(0, 0)');
  await run('and hidden, back to the field', 'popover.hidePopover()');
  // Edited or selected by a script, out of view.
  await from(0); await run('a script selects in an editing host', 'getSelection().setBaseAndExtent(edit.firstChild, 1, edit.firstChild, 2)');
  await from(0); await run('execCommand()', 'edit.focus({ preventScroll: true }); document.execCommand("insertText", false, "x")');
  await from(0); await run('a script sets a value', 'far.focus({ preventScroll: true }); far.value = "new"');
  // Typed in, away from it.
  await from(0); await js('far.focus(); scrollTo(0, 0)'); await sleep(40); await text('x'); await sleep(100); said.typed = await at();
  await from(0); await js('area.focus(); scrollTo(0, 0)'); await sleep(40); await text('x'); await sleep(100); said['typed in a text area'] = await at();
  await from(0); await js('edit.focus(); scrollTo(0, 0)'); await sleep(40); await text('x'); await sleep(100); said['typed in an editing host'] = await at();
  await from(0); await js('far.focus(); scrollTo(0, 0)'); await sleep(40); await key('Left'); await sleep(100); said['an arrow, away from the field'] = await at();
  await from(0); await js('wide.focus(); scrollTo(0, 0)'); await sleep(40); await text('x'); await sleep(100); said['typed, far to the right'] = await at();
  await from(0); await js('first.focus()'); await sleep(40);
  for (const step of ['box', 'boxed 2', 'near', 'far', 'block', 'button', 'link', 'area', 'edit', 'tall', 'wide', 'margin', 'fixed', 'last']) {
    await key('Tab'); await sleep(60);
    said[`Tab, ${step}`] = `${await js('document.activeElement.id || document.activeElement.localName')} ${await at()}`;
  }
  for (let i = 0; i < 13; i++) {
    await key('Tab', true); await sleep(60);
    said[`Shift+Tab, ${i + 1}`] = `${await js('document.activeElement.id || document.activeElement.localName')} ${await at()}`;
  }
  // Where things are in a window scrolled sideways, and a scroll that is not a whole pixel.
  await from(6400, 1400);
  said['boxes, scrolled sideways'] = await js(`[wide, far, fixed].map((e) => { const r = e.getBoundingClientRect(); return r.x + ',' + r.y; }).join(' ')`);
  said['what is there'] = await js('document.elementFromPoint(410, 110).id');
  await from(10.3, 10.75); said['on a whole pixel'] = await at();
  await js('box.scrollTop = 10.3'); said['a box too'] = await at();
  return said;
};
