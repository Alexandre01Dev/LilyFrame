'use strict';
// The window and the command line both build through the installed tool. Only
// the main process chooses the destination when the request came from a page.
const fs = require('node:fs/promises');
const path = require('node:path');
const { spawn } = require('node:child_process');

async function findTool(env) {
  const dirs = (env.PATH || '').split(path.delimiter).filter((dir) => path.isAbsolute(dir));
  if (env.HOME && path.isAbsolute(env.HOME)) dirs.unshift(path.join(env.HOME, '.frog', 'bin'));
  for (const dir of dirs) {
    const file = path.join(dir, 'unbound-web');
    try {
      await fs.access(file, fs.constants.X_OK);
      if ((await fs.stat(file)).isFile()) return file;
    } catch {}
  }
}

function publicPage(text) {
  if (typeof text !== 'string' || text.length > 8192 || /[\\\x00-\x1f]/.test(text)) return null;
  try {
    if (!/^https?:\/\/[^/]/i.test(text.trim())) return null;
    const url = new URL(text.trim());
    if (!url.hostname || url.username || url.password) return null;
    // Arguments are visible to process monitors. Never forward a fragment or
    // authentication parameters. The tool checks the address on every redirect.
    for (const key of url.searchParams.keys()) {
      if (/(?:token|secret|password|signature|api[_-]?key|^key$|^code$|^auth$|^sig$|^session)/i.test(key)) return null;
    }
    url.hash = '';
    return url;
  } catch {
    return null;
  }
}

// Both interfaces send the same data. The renderer never supplies command-line
// flags, an executable, or a destination. Validate before opening a file dialog.
function configuration(input) {
  if (typeof input === 'string') input = { url: input };
  if (!input || typeof input !== 'object' || Array.isArray(input) ||
      Object.keys(input).some((k) => !['url', 'name', 'width', 'height', 'js', 'watch', 'interval'].includes(k))) {
    return { error: 'usage', message: 'Invalid application settings.' };
  }
  const { url, name = '', width = 1200, height = 800, js = 'none', watch = false, interval = 60 } = input;
  const page = publicPage(url);
  if (!page) return { error: 'usage', field: 'url', message: 'Enter a public HTTP or HTTPS URL without credentials or tokens.' };
  if (typeof name !== 'string' || /[\x00-\x1f\x7f]/.test(name) || name.trim().startsWith('-') || name.trim().length > 120) {
    return { error: 'usage', field: 'name', message: 'Use up to 120 characters on one line. Start the name without a dash.' };
  }
  for (const [field, size] of Object.entries({ width, height })) {
    if (!['number', 'string'].includes(typeof size) || !/^\d+$/.test(String(size)) || Number(size) < 1 || Number(size) > 8192) {
      return { error: 'usage', field, message: 'Width and height must be integers from 1 to 8192 px.' };
    }
  }
  if (!['none', 'quickjs', 'v8'].includes(js)) return { error: 'usage', field: 'js', message: 'Choose None, QuickJS or V8.' };
  if (typeof watch !== 'boolean') return { error: 'usage', message: 'Invalid application settings.' };
  if (!['number', 'string'].includes(typeof interval) || !/^\d+$/.test(String(interval)) || Number(interval) < 10 || Number(interval) > 86400) {
    return { error: 'usage', field: 'interval', message: 'Choose a whole number from 10 to 86400 seconds.' };
  }
  return { page, name: name.trim(), width: Number(width), height: Number(height), js, watch, interval: Number(interval) };
}

// The only stdout records used are the expected path and two known updates.
// Bound buffering even if a subprocess writes diagnostics without a line break.
function records(stream, receive) {
  let partial = '';
  stream.setEncoding('utf8');
  stream.on('data', (chunk) => {
    const lines = (partial + chunk).split('\n');
    partial = lines.pop().slice(0, 8192);
    for (const line of lines) receive(line.replace(/\r$/, ''));
  });
  stream.on('end', () => { if (partial) receive(partial); });
}

function runTool(tool, args, env, output, watch, signal, notify) {
  return new Promise((resolve, reject) => {
    const child = spawn(tool, args, { cwd: '/', env, shell: false, detached: watch, stdio: ['ignore', watch ? 'pipe' : 'ignore', 'pipe'] });
    let omitted = false;
    let created = false;
    let timer;
    function stop() {
      if (!child.pid) return;
      child.kill('SIGTERM');
      // Keep any forced termination within this dedicated group, never the user's app.
      timer = setTimeout(() => {
        try { process.kill(-child.pid, 'SIGKILL'); } catch {}
      }, 3000);
    }
    if (watch) {
      records(child.stdout, (line) => {
        if (line === output) created = true;
        if (!created || signal?.aborted) return;
        const phase = line === output ? 'created' : line === 'Updated: ' + output ? 'updated' : line === 'Unchanged' ? 'unchanged' : null;
        if (phase) notify({ output, watching: true, phase, omitted });
      });
      signal?.addEventListener('abort', stop, { once: true });
      if (signal?.aborted) stop();
    }
    records(child.stderr, (line) => {
      if (!/^Warning:/i.test(line)) return;
      omitted = true;
      if (watch && created && !signal?.aborted) notify({ output, watching: true, phase: 'warning', omitted });
    });
    child.once('error', reject);
    child.once('close', (code) => {
      clearTimeout(timer);
      signal?.removeEventListener('abort', stop);
      resolve({ code, omitted });
    });
  });
}

async function build(input, choose, { platform = process.platform, env = process.env, signal, notify = () => {} } = {}) {
  if (platform !== 'darwin') return { error: 'unsupported', message: 'Building an app requires macOS.' };
  const settings = configuration(input);
  if (settings.error) return settings;
  const { page, name, width, height, js, watch, interval } = settings;
  try {
    const tool = await findTool(env);
    if (!tool) return { error: 'failed', message: 'Install unbound-web in ~/.frog/bin or on PATH.' };
    const stem = name.replace(/\.app$/i, '').replace(/[\\/:]/g, '-').replace(/^\.+/, '').trim();
    const suggested = stem || page.hostname.replace(/[^a-zA-Z0-9.-]/g, '-').slice(0, 120);
    const selected = await choose(suggested + '.app');
    if (selected === null) return { canceled: true };
    if (typeof selected !== 'string' || /[\x00-\x1f]/.test(selected) || path.extname(selected) !== '.app' || !path.basename(selected, '.app').trim()) {
      return { error: 'usage', message: 'Choose a name ending in .app.' };
    }
    const output = path.resolve(selected);
    // lstat also catches dangling symlinks. The tool checks again on publication.
    try {
      await fs.lstat(output);
      return { error: 'file', message: 'This destination already exists. Choose a new name.' };
    } catch (e) {
      if (e.code !== 'ENOENT') throw e;
    }
    // No debugger flags, credentials, or profiler environment in the builder.
    // Frog resolves project commands from the working directory. Start at the filesystem root.
    const childEnv = { PATH: '/usr/bin:/bin:/usr/sbin:/sbin' };
    for (const k of ['HOME', 'USER', 'LOGNAME', 'TMPDIR', 'LANG']) if (env[k]) childEnv[k] = env[k];
    const args = ['clone', page.href, '--output', output];
    if (name) args.push('--name', name);
    args.push('--width', String(width), '--height', String(height), '--js', js);
    if (watch) args.push('--watch', '--interval', String(interval));
    if (signal?.aborted) return { canceled: true };
    const { code, omitted } = await runTool(tool, args, childEnv, output, watch, signal, notify);
    if (watch && signal?.aborted) {
      const exists = await fs.lstat(path.join(output, 'Contents', 'Info.plist')).catch(() => null);
      return exists?.isFile() ? { stopped: true, output, omitted } : { canceled: true };
    }
    if (code === 0 && !watch && (await fs.lstat(output)).isDirectory() && (await fs.stat(path.join(output, 'Contents', 'Info.plist'))).isFile()) return { output, omitted };
  } catch {
    // Avoid exposing a URL or the tool's diagnostic output to logs or the page.
  }
  return { error: 'failed', message: 'Build failed. Check the URL, the destination and the unbound-web installation.' };
}

module.exports = { build, configuration };
