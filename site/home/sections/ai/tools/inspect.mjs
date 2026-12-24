// inspect.mjs <site> <page> <WxH> <calls.json> <picture.bmp> <scratch> [flags] : LilyFrame's page program with its inspector open.
// An agent reaches it through the bridge of LilyFrame's repository, makes the calls, and the window is pictured. It stops what it started.
import { spawn } from 'node:child_process'; import { existsSync, readFileSync } from 'node:fs'
const [site, page, size, calls, picture, scratch, ...flags] = process.argv.slice(2), wait = ms => new Promise(r => setTimeout(r, ms))
const program = spawn('/Applications/Unbound Browser.app/Contents/Resources/runtime/froglight', ['--site', site, '--page', page, '--size', size, '--inspect', '--inspect-port', '0', '--capture', picture, '--frames', '4000', ...flags])
let said = ''; for (const s of [program.stdout, program.stderr]) s.on('data', d => said += d)
for (let i = 0; i < 300 && !/agents at ws/.test(said); i++) await wait(100); await wait(1200)
const bridge = spawn('python3', ['$HOME/dev/alexandre/lilyframe/scripts/inspector-mcp.py', '--info', scratch + '/cache/inspector/agent.json']), waiting = new Map(); let rest = '', id = 0
bridge.stdout.on('data', d => { rest += d; for (let i; (i = rest.indexOf('\n')) >= 0; rest = rest.slice(i + 1)) try { const m = JSON.parse(rest.slice(0, i)); waiting.get(m.id)?.(m) } catch {} })
const ask = (method, params) => new Promise(r => { waiting.set(++id, r); bridge.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n') })
await ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'agent', version: '1' } })
for (const [name, given] of JSON.parse(readFileSync(calls))) await Promise.race([ask('tools/call', { name, arguments: given }), wait(15000)])
for (let i = 0; i < 400 && program.exitCode === null && !existsSync(picture); i++) await wait(100); await wait(800); bridge.kill(); program.kill(); process.exit(0)
