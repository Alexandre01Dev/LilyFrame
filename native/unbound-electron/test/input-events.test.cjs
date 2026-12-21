'use strict';
const test = require('node:test');
const assert = require('node:assert');
const { inputsOf } = require('../lib/electron/input-events.cjs');

test('the pointer is where the event says before its button', () => {
  assert.deepStrictEqual(inputsOf({ type: 'mouseDown', x: 10, y: 20, button: 'left', clickCount: 1, modifiers: ['shift'] }), [
    { e: 'move', x: 10, y: 20 },
    { e: 'button', b: 0, a: 1, m: 1 },
  ]);
  assert.deepStrictEqual(inputsOf({ type: 'mouseUp', x: 1, y: 2, button: 'right' })[1], { e: 'button', b: 1, a: 0, m: 0 });
  assert.deepStrictEqual(inputsOf({ type: 'mouseMove', x: 3, y: 4 }), [{ e: 'move', x: 3, y: 4 }]);
  assert.deepStrictEqual(inputsOf({ type: 'mouseLeave' }), [{ e: 'leave' }]);
  assert.deepStrictEqual(inputsOf({ type: 'mouseWheel', x: 5, y: 6, deltaY: -200 })[1], { e: 'scroll', dx: 0, dy: -2, m: 0 });
});

test('a key, and the character it types', () => {
  assert.deepStrictEqual(inputsOf({ type: 'keyDown', keyCode: 'a', modifiers: ['meta'] }), [{ e: 'key', k: 65, a: 1, m: 8 }]);
  assert.deepStrictEqual(inputsOf({ type: 'keyUp', keyCode: 'Return' }), [{ e: 'key', k: 257, a: 0, m: 0 }]);
  assert.deepStrictEqual(inputsOf({ type: 'keyDown', keyCode: 'F5' })[0].k, 294);
  assert.deepStrictEqual(inputsOf({ type: 'char', keyCode: 'é' }), [{ e: 'char', c: 233 }]);
  assert.deepStrictEqual(inputsOf({ type: 'char', keyCode: '\u0007' }), []);
});

test('what is not an input gives none, what is not an event is an error', () => {
  assert.deepStrictEqual(inputsOf({ type: 'teleport', x: 1 }), []);
  assert.deepStrictEqual(inputsOf({ type: 'keyDown', keyCode: 'Nothing' }), []);
  assert.deepStrictEqual(inputsOf({ type: 'mouseMove', x: NaN, y: 'a' }), [{ e: 'move', x: 0, y: 0 }]);
  assert.throws(() => inputsOf(null), TypeError);
});
