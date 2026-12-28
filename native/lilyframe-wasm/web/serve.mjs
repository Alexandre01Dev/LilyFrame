// The test page, on this machine only: node web/serve.mjs <engine.wasm> <folder that holds home/> [port]
// Then http://127.0.0.1:<port>/web/?stats (and &lang=fr, &still).
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'
const [wasm, site, port = 8437] = process.argv.slice(2), web = import.meta.dirname
if (!wasm || !site) { console.error('node web/serve.mjs <engine.wasm> <folder that holds home/> [port]'); process.exit(2) }
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.wasm': 'application/wasm', '.woff2': 'font/woff2', '.jpg': 'image/jpeg', '.png': 'image/png', '.json': 'application/json' }
const under = (root, rest) => { const file = path.resolve(root, '.' + path.sep + rest); return file === path.resolve(root) || file.startsWith(path.resolve(root) + path.sep) ? file : null }
http.createServer((ask, answer) => {
  let at; try { at = decodeURIComponent(new URL(ask.url, 'http://a').pathname) } catch { at = '/' }
  let file = at === '/lilyframe_wasm.wasm' ? wasm : at.startsWith('/web/') ? under(web, at.slice(5) || 'index.html') : at.startsWith('/site/') ? under(site, at.slice(6)) : null
  if (!file || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { answer.writeHead(at === '/' ? 302 : 404, at === '/' ? { location: '/web/?stats' } : {}); answer.end(); return }
  answer.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream', 'cache-control': 'no-store' }); fs.createReadStream(file).pipe(answer)
}).listen(+port, '127.0.0.1', () => console.log(`http://127.0.0.1:${port}/web/?stats`))
