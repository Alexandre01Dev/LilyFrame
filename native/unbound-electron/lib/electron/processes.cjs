'use strict';
// Windows' processes and the graphics memory each uses, read by a FrogLight kept open meanwhile (`froglight --scalpel-proc`,
// native/froglight/src/proc_server.rs: the table in 10 to 15 ms, 10 MB). For a browser's figures in the inspector's
// Performance panel (`win.inspector.processes()`, devtools.cjs); elsewhere `ps` or /proc says as much.
const { spawn } = require('node:child_process');

const LATE = 5000; // an answer that long to come does not come

/** The lines of its `processes`: `[{ pid, parent, time, resident, reserved, name }]`, `time` in ms, the rest in bytes. */
const table = (text) => text.split('\n').map((line) => line.split('\t')).filter((p) => p.length >= 9 && /^\d+$/.test(p[0]))
  .map(([pid, parent, , time, resident, reserved, , , name]) => ({ pid: Number(pid), parent: Number(parent), time: Number(time) / 1e4, resident: Number(resident), reserved: Number(reserved), name }));

/** Those of its `gpu`, "pid dedicated shared", an adapter each: the bytes by pid. */
function graphics(text) {
  const all = new Map();
  for (const [, pid, own, shared] of text.matchAll(/^(\d+) (\d+) (\d+)\r?$/gm)) all.set(Number(pid), (all.get(Number(pid)) || 0) + Number(own) + Number(shared));
  return all;
}

class Processes {
  /** `program`: the FrogLight that reads them. */
  constructor(program, start = spawn) {
    Object.assign(this, { program, start, child: null, text: '', waiting: new Map(), next: 1 });
  }
  open() {
    const child = this.start(this.program(), ['--scalpel-proc'], { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] });
    this.child = child;
    this.text = '';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (chunk) => this.heard(chunk));
    child.stdin.on('error', () => {});
    const gone = () => {
      if (this.child !== child) return;
      this.child = null;
      for (const done of [...this.waiting.values()]) done('');
    };
    child.on('exit', gone);
    child.on('error', gone);
    // (It is no reason for the program to stay open.)
    for (const handle of [child, child.stdin, child.stdout]) if (typeof handle.unref === 'function') handle.unref();
  }
  heard(chunk) {
    this.text += chunk;
    for (let end; (end = /^<<end (\d+)>>\r?\n/m.exec(this.text)); ) {
      const answer = this.text.slice(0, end.index);
      this.text = this.text.slice(end.index + end[0].length);
      this.waiting.get(Number(end[1]))?.(answer);
    }
  }
  ask(verb) {
    if (!this.child) this.open();
    const id = this.next++;
    return new Promise((resolve) => {
      const late = setTimeout(() => done(''), LATE);
      late.unref();
      const done = (answer) => {
        clearTimeout(late);
        this.waiting.delete(id);
        resolve(answer);
      };
      this.waiting.set(id, done);
      this.child.stdin.write(`${id} ${verb}\n`);
    });
  }
  /** Every process of the machine: `table`'s, each with its `graphics` (null where Windows does not say). */
  async look() {
    const [all, used] = await Promise.all([this.ask('processes'), this.ask('gpu')]);
    const by = graphics(used);
    return table(all).map((p) => ({ ...p, graphics: used ? by.get(p.pid) || 0 : null }));
  }
  close() {
    const { child } = this;
    if (child) child.stdin.end();
    this.child = null;
    for (const done of [...this.waiting.values()]) done('');
  }
}

module.exports = { Processes, table, graphics };
