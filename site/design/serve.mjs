// Shows this workshop without any cache: node site/design/serve.mjs [port] [address]. Prints its process number, to stop it.
// address: where the documentation is served from; what is asked of docs/ is sent there.
import { createServer } from 'node:http'
import { readFile, stat } from 'node:fs/promises'
import { join, extname, normalize } from 'node:path'
const root = new URL('..', import.meta.url).pathname, port = +(process.argv[2] ?? 8801), docs = process.argv[3]
const types = { '.html': 'text/html; charset=utf-8', '.css': 'text/css; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.webp': 'image/webp', '.jpg': 'image/jpeg', '.png': 'image/png', '.wasm': 'application/wasm' }
createServer(async (q, r) => {
  try {
    const path = normalize(decodeURIComponent(new URL(q.url, 'http://x').pathname)); let file = join(root, path)
    if (docs && path.startsWith('/docs/')) { r.writeHead(302, { location: docs + path.slice(5) }); return r.end() }
    if (!file.startsWith(root)) throw 0
    if ((await stat(file)).isDirectory()) { if (!path.endsWith('/')) { r.writeHead(301, { location: path + '/' }); return r.end() } file = join(file, 'index.html') }
    const body = await readFile(file); r.writeHead(200, { 'content-type': types[extname(file)] ?? 'text/plain; charset=utf-8', 'cache-control': 'no-store' }); r.end(body)
  } catch { r.writeHead(404); r.end('404') }
}).listen(port, '127.0.0.1', () => console.log(`http://localhost:${port}/design/  process ${process.pid}`))
