// ES modules (a package's exports, createRequire, data: imports), child processes and sockets (unix, TCP).
import fs, { readFileSync } from 'node:fs';
import def, { kind } from 'pkg';
import sub from 'pkg/sub';
import { createRequire } from 'module';
import { spawn, execFile, execSync } from 'child_process';
import net from 'net';
import { promisify } from 'util';
const require = createRequire(import.meta.url);
console.log(def, kind, sub(), require('pkg').kind, typeof readFileSync, typeof fs.statSync, import.meta.url.startsWith('file:'), import.meta.dirname === process.cwd());
const data = await import('data:text/javascript;base64,' + Buffer.from('export const v = 41 + 1;').toString('base64'));
console.log('data', data.v);
console.log('execSync', execSync('/bin/echo hi').toString().trim());
const { stdout } = await promisify(execFile)('/bin/echo', ['a', 'b']);
console.log('execFile', stdout.trim());
await new Promise((resolve) => {
  const c = spawn('/bin/sh', ['-c', 'cat; echo err >&2; exit 3']);
  let out = '', err = '';
  c.stdout.on('data', (d) => (out += d));
  c.stderr.on('data', (d) => (err += d));
  c.on('exit', (code, sig) => console.log('exit', code, sig));
  c.on('close', (code) => { console.log('close', code, JSON.stringify(out), JSON.stringify(err)); resolve(); });
  c.stdin.end('piped input');
});
await new Promise((resolve) => {
  const sock = `/tmp/lfjs-nt-${process.pid}.sock`;
  try { fs.unlinkSync(sock); } catch {}
  const server = net.createServer((s) => { s.on('data', (d) => s.end('echo:' + d)); });
  server.listen(sock, () => {
    const c = net.connect(sock, () => c.write('ping'));
    let got = '';
    c.on('data', (d) => (got += d));
    c.on('end', () => { console.log('net', got); server.close(() => { console.log('socket file left', fs.existsSync(sock)); resolve(); }); });
  });
});
const tcp = net.createServer((s) => s.end('tcp-ok')).listen(0, '127.0.0.1', () => {
  const { port } = tcp.address();
  // The server's connection is never read: its end must still come, or the server never closes (nor the program ends).
  net.connect(port, '127.0.0.1').on('data', (d) => { console.log('tcp', String(d)); tcp.close(() => console.log('tcp server closed')); });
});
