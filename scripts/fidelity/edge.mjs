// What the scripts that drive Edge 158 share (edgeboxes, edgeref, walkdiff): its path, the types the pages are served
// with, a page served as the site bench serves it, and the DevTools protocol over its WebSocket.
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
export const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
export const TYPES = { '.html': 'text/html; charset=utf-8', '.htm': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.webp': 'image/webp', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf', '.mp4': 'video/mp4', '.vtt': 'text/vtt', '.json': 'application/json' };
export const sleep = ms => new Promise(r => setTimeout(r, ms));

// A site's folder served on a free port of 127.0.0.1, as the site bench serves it.
export function serve(root) {
  const server = http.createServer((req, res) => {
    // The page is shown as the site bench shows it: in a 1000×1000 frame of an empty page (the frame draws its own
    // scrollbar; headless Edge draws none for a top-level page).
    if (req.url === '/__frame.html') {
      res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      res.end('<!doctype html><meta charset=utf-8><body style="margin:0;overflow:hidden"><iframe id=f src="/index.html" style="width:1000px;height:1000px;border:0;display:block"></iframe>');
      return;
    }
    const file = path.join(root, decodeURIComponent(new URL(req.url, 'http://x').pathname)); // NOSONAR the base only lets URL parse a relative request path; nothing is fetched
    if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return; }
    // As the site bench serves a page: nothing from outside, scripts blocked.
    res.writeHead(200, { 'Content-Type': TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream', 'Content-Security-Policy': "default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; media-src 'self'" });
    res.end(fs.readFileSync(file));
  });
  return new Promise(r => server.listen(0, '127.0.0.1', () => r(server)));
}
export class Cdp {
  // `wait`: how long `once` waits by default for an event (ms).
  constructor(url, wait = 20000) { this.ws = new WebSocket(url); this.timeout = wait; this.id = 0; this.wait = new Map(); this.listeners = [];
    this.ws.onmessage = m => { const j = JSON.parse(m.data); if (j.id && this.wait.has(j.id)) { const { ok, ko } = this.wait.get(j.id); this.wait.delete(j.id); j.error ? ko(new Error(j.error.message)) : ok(j.result); } else for (const l of this.listeners) l(j); };
    this.open = new Promise((ok, ko) => { this.ws.onopen = ok; this.ws.onerror = ko; }); }
  send(method, params = {}, sessionId) { const id = ++this.id; this.ws.send(JSON.stringify({ id, method, params, sessionId })); return new Promise((ok, ko) => this.wait.set(id, { ok, ko })); }
  once(method, sessionId, timeout = this.timeout) { return new Promise(ok => { const t = setTimeout(() => ok(null), timeout); const l = j => { if (j.method === method && j.sessionId === sessionId) { clearTimeout(t); this.listeners = this.listeners.filter(x => x !== l); ok(j.params); } }; this.listeners.push(l); }); }
}
