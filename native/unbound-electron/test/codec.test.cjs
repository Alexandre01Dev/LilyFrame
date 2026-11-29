'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { codec, unboundCodec } = require('../lib/codec.cjs');

const round = (v) => codec.decode(JSON.parse(JSON.stringify(codec.encode(v))));

test('JSON values pass as they are', () => {
  for (const v of ['text', 42, 0.5, true, false, null, [1, 'a', null], { a: 1, b: { c: [2] } }]) {
    assert.deepEqual(codec.encode(v), v);
    assert.deepEqual(round(v), v);
  }
});

test('numbers JSON has no form for', () => {
  assert.ok(Number.isNaN(round(NaN)));
  assert.equal(round(Infinity), Infinity);
  assert.equal(round(-Infinity), -Infinity);
  assert.ok(Object.is(round(-0), -0));
  assert.equal(round(12n), 12n);
});

test('undefined, in an array and as a member', () => {
  assert.equal(round(undefined), undefined);
  const a = round([1, undefined, 3]);
  assert.equal(a.length, 3);
  assert.equal(a[1], undefined);
  const o = round({ x: undefined });
  assert.ok('x' in o);
});

test('bytes: Uint8Array, Buffer, other typed arrays, ArrayBuffer, DataView', () => {
  const u8 = round(new Uint8Array([0, 1, 255]));
  assert.ok(u8 instanceof Uint8Array);
  assert.deepEqual([...u8], [0, 1, 255]);
  const fromBuffer = round(Buffer.from('hi'));
  assert.ok(fromBuffer instanceof Uint8Array);
  assert.equal(Buffer.from(fromBuffer).toString(), 'hi');
  const f32 = round(new Float32Array([1.5, -2]));
  assert.ok(f32 instanceof Float32Array);
  assert.deepEqual([...f32], [1.5, -2]);
  // A view into a bigger buffer carries only its own bytes.
  const big = new Uint8Array([9, 9, 1, 2, 9]);
  assert.deepEqual([...round(big.subarray(2, 4))], [1, 2]);
  const ab = round(new Uint8Array([7, 8]).buffer);
  assert.ok(ab instanceof ArrayBuffer);
  assert.deepEqual([...new Uint8Array(ab)], [7, 8]);
  const dv = round(new DataView(new Uint8Array([5]).buffer));
  assert.ok(dv instanceof DataView);
  assert.equal(dv.getUint8(0), 5);
});

test('dates, regular expressions, maps, sets, errors', () => {
  const d = round(new Date(1234));
  assert.ok(d instanceof Date);
  assert.equal(d.getTime(), 1234);
  assert.ok(Number.isNaN(round(new Date(NaN)).getTime()));
  const r = round(/a.b/gi);
  assert.equal(r.source, 'a.b');
  assert.equal(r.flags, 'gi');
  const m = round(new Map([[1, 'one'], ['k', { v: 2 }]]));
  assert.equal(m.get(1), 'one');
  assert.deepEqual(m.get('k'), { v: 2 });
  const s = round(new Set([1, 'a']));
  assert.ok(s.has(1) && s.has('a'));
  const e = Object.assign(new TypeError('bad'), { code: 'E_BAD' });
  const back = round(e);
  assert.ok(back instanceof TypeError);
  assert.equal(back.message, 'bad');
  assert.equal(back.code, 'E_BAD');
  const custom = round(Object.assign(new Error('x'), { name: 'Canceled' }));
  assert.equal(custom.name, 'Canceled');
});

test('an object of its own with a `$` member is not taken for a tag', () => {
  const v = { $: 'u8', d: 'not base64' };
  assert.deepEqual(round(v), v);
  assert.deepEqual(round({ inner: { $: 'date', v: 1 } }), { inner: { $: 'date', v: 1 } });
});

test('functions and symbols in an object are left out; a cycle throws', () => {
  assert.deepEqual(round({ a: 1, f() {}, s: Symbol('x') }), { a: 1 });
  const cyclic = { a: 1 };
  cyclic.self = cyclic;
  assert.throws(() => codec.encode(cyclic), /contains itself/);
  // (A value seen twice but not inside itself is copied twice.)
  const shared = { n: 1 };
  assert.deepEqual(round([shared, shared]), [{ n: 1 }, { n: 1 }]);
});

test('arguments lists', () => {
  const args = codec.decodeArgs(JSON.parse(JSON.stringify(codec.encodeArgs([1, undefined, new Uint8Array([3])]))));
  assert.equal(args.length, 3);
  assert.equal(args[1], undefined);
  assert.ok(args[2] instanceof Uint8Array);
  assert.deepEqual(codec.decodeArgs(null), []);
});

test('the codec is given its side’s base64 (the page’s plugin)', () => {
  const calls = [];
  const fake = unboundCodec({
    encode: (bytes) => {
      calls.push('encode');
      return Buffer.from(bytes).toString('base64');
    },
    decode: (text) => {
      calls.push('decode');
      return new Uint8Array(Buffer.from(text, 'base64'));
    },
  });
  const back = fake.decode(fake.encode(new Uint8Array([1])));
  assert.deepEqual([...back], [1]);
  assert.deepEqual(calls, ['encode', 'decode']);
  // Its source runs on its own (it is given to the page as text).
  const again = new Function(`return (${unboundCodec.toString()})`)();
  assert.equal(typeof again({ encode() {}, decode() {} }).encode, 'function');
});
