
  // ---- child_process: real processes, started by the host (io.rs); their pipes are net.Sockets over its threads. ----
  // A child gets the script's environment (process.env, not the host's) and its cwd. fork() runs execPath, a real
  // node, but without the IPC channel: `process.send` does not exist in the child (docs/node-isolate.md).

  defineBuiltin('child_process', () => {
    const { Socket } = builtin('net');

    const envArray = (env) => {
      const out = [];
      for (const k of Object.keys(env)) if (env[k] !== undefined) out.push(`${k}=${env[k]}`);
      return out;
    };
    const cwdOf = (cwd) => (cwd == null ? process.cwd() : pathModule().resolve(process.cwd(), cwd instanceof URL ? fileURLToPath(cwd) : String(cwd)));
    const shellOf = (shell) => (typeof shell === 'string' ? shell : '/bin/sh');

    // spawn's arguments, normalized as Node's normalizeSpawnArguments does.
    function normalize(file, args, o) {
      if (typeof file !== 'string' || file === '') throw invalidArgType('file', 'a non-empty string', file);
      if (Array.isArray(args)) args = args.map(String);
      else { if (args != null && typeof args === 'object') o = args; args = []; }
      o = { ...(o || {}) };
      if (o.shell) {
        const command = [file, ...args].join(' ');
        file = shellOf(o.shell);
        args = ['-c', command];
      }
      return { file, args, o, argv0: o.argv0 === undefined ? file : String(o.argv0) };
    }

    // An `stdio` entry as the host takes it: a pipe's id, -1 to inherit, 0 for nothing.
    function stdioList(stdio) {
      if (stdio === undefined || stdio === null) stdio = 'pipe';
      if (typeof stdio === 'string') stdio = [stdio, stdio, stdio];
      const out = [];
      for (let i = 0; i < 3; i++) {
        const v = stdio[i];
        if (v === undefined || v === null || v === 'pipe' || v === 'overlapped') out.push('pipe');
        else if (v === 'inherit' || v === i || (typeof v === 'object' && v !== null && v.fd === i)) out.push('inherit');
        else out.push('ignore');
      }
      return { kinds: out, ipc: Array.isArray(stdio) && stdio.includes('ipc') };
    }

    class ChildProcess extends EventEmitter {
      constructor() {
        super();
        this.pid = undefined;
        this.exitCode = null;
        this.signalCode = null;
        this.killed = false;
        this.connected = false;
        this.stdin = null;
        this.stdout = null;
        this.stderr = null;
        this.stdio = [null, null, null];
        this.spawnfile = undefined;
        this.spawnargs = [];
        this._ref = true;
        this._refed = false;
        this._closesNeeded = 1;
        this._closesGot = 0;
        this._exited = false;
      }
      spawn(o) {
        const { kinds, ipc } = stdioList(o.stdio);
        this.spawnfile = o.file;
        this.spawnargs = o.args;
        const ids = kinds.map((k) => (k === 'pipe' ? newHandle({}) : k === 'inherit' ? -1 : 0));
        const id = newHandle({ onExit: (code, signal) => this._onExit(code, signal) });
        try {
          this.pid = lf.spawn(id, o.file, o.args.slice(1), o.cwd, o.envPairs, ids[0], ids[1], ids[2], !!o.detached, o.args[0]);
        } catch (e) {
          handles.delete(id);
          for (const i of ids) if (i > 0) handles.delete(i);
          e.syscall = `spawn ${o.file}`;
          e.path = o.file;
          e.spawnargs = o.args.slice(1);
          process.nextTick(() => {
            this.emit('error', e);
            this._exited = true;
            this.exitCode = e.errno;
            this._maybeClose();
          });
          return e;
        }
        this._refed = true;
        loopRef();
        if (!this._ref) this.unref();
        for (let i = 0; i < 3; i++) {
          if (ids[i] <= 0) continue;
          handles.delete(ids[i]);
          const s = new Socket({ handle: ids[i], readable: i !== 0, writable: i === 0 });
          this.stdio[i] = s;
          if (i !== 0) {
            this._closesNeeded++;
            s.once('close', () => this._maybeClose());
          }
        }
        [this.stdin, this.stdout, this.stderr] = this.stdio;
        if (ipc) this.send = (m, h, o, cb) => {
          cb = [h, o, cb].find((f) => typeof f === 'function');
          const e = notSupported("child_process' IPC channel");
          if (cb) process.nextTick(cb, e); else process.nextTick(() => this.emit('error', e));
          return false;
        };
        if (o.timeout > 0) {
          const t = setTimeout(() => this.kill(o.killSignal), o.timeout);
          t.unref();
          this.once('exit', () => clearTimeout(t));
        }
        if (o.signal) {
          const abort = () => { if (this.kill(o.killSignal)) this.emit('error', new DOMException('The operation was aborted', 'AbortError')); };
          if (o.signal.aborted) process.nextTick(abort);
          else { o.signal.addEventListener('abort', abort, { once: true }); this.once('exit', () => o.signal.removeEventListener('abort', abort)); }
        }
        process.nextTick(() => this.emit('spawn'));
        return null;
      }
      _onExit(code, signal) {
        if (this._refed) { this._refed = false; loopUnref(); }
        this._exited = true;
        this.exitCode = code;
        this.signalCode = signal;
        if (this.stdin) this.stdin.destroy();
        this.emit('exit', this.exitCode, this.signalCode);
        this._maybeClose();
      }
      _maybeClose() {
        if (++this._closesGot === this._closesNeeded) this.emit('close', this.exitCode, this.signalCode);
      }
      kill(sig) {
        if (this.pid === undefined || this._exited) return false;
        const errno = lf.kill(this.pid, sig === undefined ? info.signals.SIGTERM : typeof sig === 'number' ? sig : info.signals[sig] ?? (() => { throw nodeError(TypeError, 'ERR_UNKNOWN_SIGNAL', `Unknown signal: ${sig}`); })());
        if (errno === 0) { this.killed = true; return true; }
        if (errno !== info.errno.ESRCH) this.emit('error', uvError(errno, 'kill'));
        return false;
      }
      ref() { this._ref = true; if (!this._refed && this.pid !== undefined && !this._exited) { this._refed = true; loopRef(); } }
      unref() { this._ref = false; if (this._refed) { this._refed = false; loopUnref(); } }
      disconnect() { this.connected = false; }
      [Symbol.dispose || Symbol.for('nodejs.dispose')]() { if (!this.killed) this.kill(); }
    }

    function spawn(file, args, o) {
      const n = normalize(file, args, o);
      const child = new ChildProcess();
      child.spawn({
        file: n.file,
        args: [n.argv0, ...n.args],
        cwd: cwdOf(n.o.cwd),
        envPairs: envArray(n.o.env || process.env),
        stdio: n.o.stdio,
        detached: n.o.detached,
        timeout: n.o.timeout,
        killSignal: n.o.killSignal,
        signal: n.o.signal,
      });
      return child;
    }

    // exec and execFile: the outputs gathered, then the callback.
    function execFile(file, args, o, cb) {
      if (typeof args === 'function') { cb = args; args = []; o = {}; }
      else if (!Array.isArray(args)) { cb = o; o = args; args = []; }
      if (typeof o === 'function') { cb = o; o = {}; }
      o = { encoding: 'utf8', timeout: 0, maxBuffer: 1024 * 1024, killSignal: 'SIGTERM', ...(o || {}) };
      const child = spawn(file, args, { ...o, stdio: 'pipe', timeout: 0 });
      const out = [], err = [];
      let outLen = 0, errLen = 0, failure = null, timer = null, done = false;
      const text = (chunks) => {
        const b = Buffer.concat(chunks);
        return o.encoding && o.encoding !== 'buffer' && Buffer.isEncoding(o.encoding) ? b.toString(o.encoding) : b;
      };
      const finish = (code, signal) => {
        if (done) return;
        done = true;
        if (timer) clearTimeout(timer);
        if (!cb) return;
        const stdout = text(out), stderr = text(err);
        const cmd = [file, ...args].join(' ');
        if (failure === null && code === 0 && signal === null) return cb(null, stdout, stderr);
        const e = failure || new Error(`Command failed: ${cmd}\n${stderr}`);
        if (!failure) { e.code = code < 0 ? errnoNames[-code] || code : code; e.killed = child.killed; e.signal = signal; }
        e.cmd = cmd;
        e.stdout = stdout;
        e.stderr = stderr;
        cb(e, stdout, stderr);
      };
      const gather = (stream, chunks, which) => {
        if (!stream) return;
        stream.on('data', (c) => {
          chunks.push(c);
          const len = which === 1 ? (outLen += c.length) : (errLen += c.length);
          if (len > o.maxBuffer && failure === null) {
            failure = nodeError(RangeError, 'ERR_CHILD_PROCESS_STDIO_MAXBUFFER', `${which === 1 ? 'stdout' : 'stderr'} maxBuffer length exceeded`);
            child.kill(o.killSignal);
          }
        });
      };
      gather(child.stdout, out, 1);
      gather(child.stderr, err, 2);
      if (o.timeout > 0) timer = setTimeout(() => { child.kill(o.killSignal); }, o.timeout);
      child.on('close', finish);
      child.on('error', (e) => { failure = failure || e; if (child.pid === undefined) finish(e.errno, null); });
      return child;
    }
    const exec = (command, o, cb) => {
      if (typeof o === 'function') { cb = o; o = {}; }
      o = { ...(o || {}) };
      return execFile(shellOf(o.shell), ['-c', command], { ...o, shell: false }, cb);
    };
    const promised = (run) => (...args) => {
      let child;
      const p = new Promise((resolve, reject) => {
        child = run(...args, (e, stdout, stderr) => (e ? reject(Object.assign(e, { stdout, stderr })) : resolve({ stdout, stderr })));
      });
      p.child = child;
      return p;
    };
    exec[promisifyCustom] = promised(exec);
    execFile[promisifyCustom] = promised(execFile);

    function fork(modulePath, args, o) {
      if (!Array.isArray(args)) { if (args != null && typeof args === 'object') o = args; args = []; }
      o = { ...(o || {}) };
      const execArgv = o.execArgv || process.execArgv;
      const stdio = o.stdio || (o.silent ? ['pipe', 'pipe', 'pipe', 'ipc'] : ['inherit', 'inherit', 'inherit', 'ipc']);
      const path = modulePath instanceof URL ? fileURLToPath(modulePath) : String(modulePath);
      return spawn(o.execPath || process.execPath, [...execArgv, path, ...args], { ...o, stdio, shell: false });
    }

    // The synchronous ones: the host runs the child to its end, on this thread.
    function spawnSync(file, args, o) {
      const n = normalize(file, args, o);
      o = n.o;
      const { kinds } = stdioList(o.stdio);
      const code = (k) => (k === 'pipe' ? 1 : k === 'inherit' ? -1 : 0);
      let input = o.input;
      if (typeof input === 'string') input = Buffer.from(input, o.encoding && o.encoding !== 'buffer' ? o.encoding : 'utf8');
      const killSignal = o.killSignal === undefined ? info.signals.SIGTERM : typeof o.killSignal === 'number' ? o.killSignal : info.signals[o.killSignal];
      const decode = (b) => (o.encoding && o.encoding !== 'buffer' && Buffer.isEncoding(o.encoding) ? toBuffer(b).toString(o.encoding) : toBuffer(b));
      try {
        const r = lf.spawnSync(n.file, n.args, cwdOf(o.cwd), envArray(o.env || process.env), code(kinds[0]), code(kinds[1]), code(kinds[2]), false, n.argv0,
          input === undefined ? null : input, o.timeout || 0, killSignal);
        const stdout = kinds[1] === 'pipe' ? decode(r.stdout) : null;
        const stderr = kinds[2] === 'pipe' ? decode(r.stderr) : null;
        const result = { pid: r.pid, output: [null, stdout, stderr], stdout, stderr, status: r.status, signal: r.signal };
        if (r.timedOut) result.error = uvError(info.errno.ETIMEDOUT, `spawnSync ${n.file}`);
        else if (o.maxBuffer !== undefined && ((stdout && stdout.length > o.maxBuffer) || (stderr && stderr.length > o.maxBuffer))) result.error = uvError(info.errno.ENOBUFS, `spawnSync ${n.file}`);
        return result;
      } catch (e) {
        e.syscall = `spawnSync ${n.file}`;
        e.path = n.file;
        e.spawnargs = n.args;
        return { pid: 0, output: null, stdout: null, stderr: null, status: null, signal: null, error: e };
      }
    }
    function checkSync(r, cmd) {
      if (r.error) throw r.error;
      if (r.status !== 0 || r.signal !== null) {
        let m = `Command failed: ${cmd}`;
        if (r.stderr && r.stderr.length) m += `\n${r.stderr.toString()}`;
        const e = new Error(m);
        Object.assign(e, { status: r.status, signal: r.signal, output: r.output, pid: r.pid, stdout: r.stdout, stderr: r.stderr });
        throw e;
      }
    }
    function execFileSync(file, args, o) {
      if (!Array.isArray(args)) { if (args != null && typeof args === 'object') o = args; args = []; }
      o = { stdio: ['pipe', 'pipe', 'inherit'], ...(o || {}) };
      const r = spawnSync(file, args, o);
      checkSync(r, [file, ...args].join(' '));
      return r.stdout;
    }
    function execSync(command, o) {
      o = { stdio: ['pipe', 'pipe', 'inherit'], ...(o || {}) };
      const r = spawnSync(shellOf(o.shell), ['-c', command], { ...o, shell: false });
      checkSync(r, command);
      return r.stdout;
    }

    return { ChildProcess, spawn, exec, execFile, fork, spawnSync, execSync, execFileSync, _forkChild() {} };
  });
