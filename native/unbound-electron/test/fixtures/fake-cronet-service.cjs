'use strict';
// A stand-in for lilyframe-cronet-service in unbound-electron's tests: its protocol (native/lilyframe-cronet/src/
// service.rs), each request made with Node's http (HTTP/1.1, no Chromium). Started as the real one is, with Chromium's
// library as its argument; without one it says `fatal` and exits, as the real one does.
//
// FAKE_CRONET_LOG: a file each request is appended to, as a line of JSON ({ url, method, headers, body }).
// FAKE_CRONET_MODE: `exit-at-start` (exits before `ready`), `exit-on-request` (exits on its first request),
// `hang` (never answers a request).

const fs = require('node:fs');
const http = require('node:http');

const library = process.argv[2] || process.env.LILYFRAME_CRONET;
const mode = process.env.FAKE_CRONET_MODE || '';

function out(message, payload = null) {
  process.stdout.write(`${JSON.stringify({ ...message, n: payload ? payload.length : 0 })}\n`);
  if (payload && payload.length) process.stdout.write(payload);
}

if (!library) {
  out({ op: 'fatal', message: 'no Chromium library: give its path as the argument, or in LILYFRAME_CRONET' });
  process.exit(1);
}
if (mode === 'exit-at-start') process.exit(3);
out({ op: 'ready', version: '0.0.0.0-unbound-electron-test' });

const NET = { ECONNREFUSED: [-102, 'ERR_CONNECTION_REFUSED'], ENOTFOUND: [-105, 'ERR_NAME_NOT_RESOLVED'] };
const live = new Map();

function send(id, message, body) {
  if (process.env.FAKE_CRONET_LOG) {
    fs.appendFileSync(process.env.FAKE_CRONET_LOG, `${JSON.stringify({ url: message.url, method: message.method, headers: message.headers, body: body.toString('latin1') })}\n`);
  }
  if (mode === 'exit-on-request') process.exit(4);
  if (mode === 'hang') return;
  const headers = {};
  for (const [k, v] of message.headers) headers[k] = k in headers ? `${headers[k]}, ${v}` : v;
  const request = http.request(message.url, { method: message.method, headers });
  live.set(id, request);
  request.on('response', (response) => {
    const pairs = [];
    for (let i = 0; i < response.rawHeaders.length; i += 2) pairs.push([response.rawHeaders[i], response.rawHeaders[i + 1]]);
    const location = response.statusCode >= 300 && response.statusCode < 400 && response.headers.location ? new URL(response.headers.location, message.url).href : null;
    out({ id, op: 'head', status: response.statusCode, statusText: response.statusMessage || '', url: message.url, protocol: 'http/1.1', cached: false, location, headers: pairs });
    if (location) {
      // One hop: a redirect's head, then its end; the client follows it.
      live.delete(id);
      response.destroy();
      out({ id, op: 'end' });
      return;
    }
    response.on('data', (chunk) => out({ id, op: 'data' }, chunk));
    response.on('end', () => {
      if (live.delete(id)) out({ id, op: 'end' });
    });
  });
  request.on('error', (e) => {
    if (!live.delete(id)) return;
    const [net, name] = NET[e.code] || [-2, 'ERR_FAILED'];
    out({ id, op: 'error', net, name, message: `net::${name}` });
  });
  request.end(body.length ? body : undefined);
}

let buffer = Buffer.alloc(0);
let waiting = null;
process.stdin.on('data', (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  for (;;) {
    if (!waiting) {
      const end = buffer.indexOf(10);
      if (end < 0) return;
      waiting = JSON.parse(buffer.subarray(0, end).toString('utf8'));
      buffer = buffer.subarray(end + 1);
    }
    if (buffer.length < waiting.n) return;
    const body = buffer.subarray(0, waiting.n);
    buffer = buffer.subarray(waiting.n);
    const message = waiting;
    waiting = null;
    if (message.op === 'send') send(message.id, message, body);
    else if (message.op === 'cancel') {
      const request = live.get(message.id);
      if (request && live.delete(message.id)) {
        request.destroy();
        out({ id: message.id, op: 'error', net: -3, name: 'ERR_ABORTED', message: 'net::ERR_ABORTED' });
      }
    }
  }
});
process.stdin.on('end', () => process.exit(0));
