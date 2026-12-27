// The program of the browser's own windows (its frame, what floats on the pages, the relief's bar): the real page and its real
// script (../fenetre/), which speaks to the browser through `froglet`. What it says goes to the caller, `{ channel, text }`, and
// what the caller sends the same way comes to it.
import { World } from './page.js';
import { KeyboardEvent } from './events.js';

export async function start(instance, given = {}) {
  const world = new World(instance, given);
  const send = (channel, text) => {
    instance.post({ channel, text });
    if (channel === 'select-all') queueMicrotask(() => selects(world.doc.activeElement));
  };
  globalThis.parent = { unbound: { fenetre: () => ({ send }) } };     // the page's own first line asks its parent
  const { message } = world;
  world.message = data => (data.channel ? globalThis.froglet?.message(data.channel, data.text) : message.call(world, data));
  await world.run();
  return world;
}

/** The window asks for the whole of its field to be selected, and waits for the key that says so: once the pointer's release is told to its
 *  end, and before the next letter comes. */
function selects(field) {
  field.select?.();
  field.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', code: 'KeyA', metaKey: true, bubbles: true, cancelable: true }));
}
