// The WHATWG streams (globals and stream/web) and the WebSocket global, which never connects here: Node's does, to a
// port nothing listens on, and fails the same way (error, then close 1006).
(async () => {
  console.log(typeof WebSocket, WebSocket.CONNECTING, WebSocket.OPEN, WebSocket.CLOSING, WebSocket.CLOSED);
  console.log(typeof ReadableStream, typeof WritableStream, typeof TransformStream, require('stream/web').ReadableStream === ReadableStream);
  const r = new ReadableStream({ start(c) { c.enqueue('a'); c.enqueue('b'); c.close(); } })
    .pipeThrough(new TransformStream({ transform(ch, c) { c.enqueue(ch.toUpperCase()); } }));
  const got = [];
  for await (const chunk of r) got.push(chunk);
  console.log('stream', got.join(''));
  const written = [];
  const w = new WritableStream({ write(chunk) { written.push(chunk); } }).getWriter();
  await w.write('x'); await w.write('y'); await w.close();
  console.log('written', written.join(''));
  const parts = [];
  // (How the bytes are cut into chunks is the implementation's: Node gives one per part.)
  for await (const chunk of new Blob(['hé', 'llo']).stream()) parts.push(chunk);
  console.log('blob', [...new Set(parts.map((c) => c.constructor.name))].join(), Buffer.concat(parts).toString());
  const ws = new WebSocket('ws://127.0.0.1:1/x');
  console.log('state', ws.readyState, ws.url);
  try { ws.send('too early'); } catch (e) { console.log('send', e.name); }
  await new Promise((resolve) => {
    ws.onerror = () => console.log('error', ws.readyState);
    ws.addEventListener('close', (e) => { console.log('close', e.code, e.wasClean, ws.readyState); resolve(); });
  });
  try { new WebSocket('ftp://x'); } catch (e) { console.log('bad url', e.name); } // NOSONAR: a scheme WebSocket must refuse, the case's point
})().catch((e) => { console.error(e); process.exitCode = 1; });
