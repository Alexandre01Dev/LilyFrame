'use strict';
// A single renderer for an opt-in packaged app. An older binary cannot send
// the marker. Without it, or if the app changes the launch options, take()
// falls back to the ordinary spawn. Only an adopted child may connect.
function reserve(spawnWindow, request, timeoutMs = 3000) {
  const cwd = process.cwd();
  const settings = () => Object.keys(process.env)
    .filter((name) => /^(?:FROG|LFJS_|LILYFRAME_|UNBOUND_ELECTRON_|Malloc|LC_|XDG_|HOME$|CFFIXED_USER_HOME$|TMPDIR$|LANG$|TZ$)/.test(name))
    .sort().map((name) => name + '=' + process.env[name]).join('\0');
  const env = settings();
  const child = spawnWindow({ ...request, page: 'index.html', prepare: true });
  let active = true;
  let ready = false;
  let line = '';
  const timer = setTimeout(cancel, timeoutMs).unref();
  function inspect(chunk) {
    const lines = (line + chunk).split('\n');
    line = lines.pop().slice(-128);
    if (lines.includes('froglight: preparing window')) {
      ready = true;
      child.stdout.off('data', inspect);
    }
  }
  function release() {
    active = false;
    clearTimeout(timer);
    process.off('exit', cancel);
    child.stdout.off('data', inspect);
    child.off('exit', release);
  }
  function cancel() {
    if (!active) return;
    release();
    child.kill();
  }
  process.once('exit', cancel);
  child.stdout.on('data', inspect);
  child.stdin.on('error', cancel);
  child.once('error', release);
  child.once('exit', release);
  child.unref?.();
  for (const pipe of child.stdio || []) pipe?.unref?.();
  return function take(options) {
    if (!active) return null;
    if (!ready || child.killed || child.exitCode != null || child.signalCode != null || child.stdin.destroyed ||
        !options || options.id !== request.id || options.site !== request.site ||
        options.endpoint !== request.endpoint || options.token !== request.token || options.jsFlags ||
        options.args?.length || !options.extra || cwd !== process.cwd() || env !== settings()) {
      if (process.env.FROGLIGHT_TRACE_START) {
        const reason = !ready ? 'not ready' : !options ? 'not local' : cwd !== process.cwd() ? 'cwd' :
          env !== settings() ? 'environment' : options.jsFlags ? 'flags' : 'different window';
        process.stderr.write('unbound-electron: discarding prepared window (' + reason + ')\n');
      }
      cancel();
      return null;
    }
    release();
    child.ref?.();
    for (const pipe of child.stdio || []) pipe?.ref?.();
    child.stdin.end('1');
    return child;
  };
}

module.exports = { reserve };
