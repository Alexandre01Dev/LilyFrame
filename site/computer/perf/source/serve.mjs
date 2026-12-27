// node serve.mjs <folder> <port> : a plain static server, for measures (one can hold the page as it was before beside the page as it is)
import { createServer } from 'node:http'
import { readFile, stat } from 'node:fs/promises'
import path from 'node:path'
const [folder, port] = process.argv.slice(2), KIND = { html: 'text/html; charset=utf-8', js: 'text/javascript; charset=utf-8', mjs: 'text/javascript; charset=utf-8', css: 'text/css; charset=utf-8', json: 'application/json', svg: 'image/svg+xml', webp: 'image/webp', png: 'image/png', jpg: 'image/jpeg', woff2: 'font/woff2', wasm: 'application/wasm', mp4: 'video/mp4' }
createServer(async (q, r) => {
  let file = path.join(folder, path.normalize(decodeURIComponent(new URL(q.url, 'http://x').pathname)))
  try { if ((await stat(file)).isDirectory()) file = path.join(file, 'index.html'); const data = await readFile(file); r.writeHead(200, { 'content-type': KIND[file.split('.').pop()] ?? 'application/octet-stream', 'cache-control': 'no-cache', 'content-length': data.length }); r.end(data) } catch { r.writeHead(404); r.end('not here') }
}).listen(+port, '127.0.0.1')
