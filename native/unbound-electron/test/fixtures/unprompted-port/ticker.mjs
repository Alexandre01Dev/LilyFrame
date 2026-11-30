// The utility process: once a port's page side says `go`, it posts `COUNT` messages on it, one every 300 ms, each
// with the time it was posted (a shell's output, written when the shell writes, not in answer to the page). Asked to
// exit, it exits with 4.
const count = Number(process.argv[2] || 4);
process.parentPort.on('message', (e) => {
  if (e.data === 'exit') process.exit(4);
  const [port] = e.ports;
  if (!port) return;
  port.on('message', (m) => {
    if (m.data !== 'go') return;
    let n = 0;
    const timer = setInterval(() => {
      // (UNPROMPTED_BINARY=1: bytes, as VS Code's IPC posts a VSBuffer's: the time as text.)
      const posted = Date.now();
      port.postMessage(process.env.UNPROMPTED_BINARY === '1' ? new TextEncoder().encode(`${n} ${posted}`) : { n, posted });
      if (++n === count) clearInterval(timer);
    }, 300);
  });
  port.start();
});
