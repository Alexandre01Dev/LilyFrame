// A utility process's module (utility.test.cjs forks it, as a process or a thread): it says where it runs, writes to
// its stdout, talks to a peer over a port it is given, and runs its heap out when asked.
import { isMainThread } from 'node:worker_threads';

process.parentPort.on('message', (e) => {
  const { ask } = e.data;
  if (ask === 'where') {
    process.parentPort.postMessage({
      cwd: process.cwd(),
      probe: process.env.UNBOUND_PROBE,
      thread: !isMainThread,
      pid: process.pid,
    });
  } else if (ask === 'log') {
    console.log(`stdout of ${e.data.name}`);
    console.error(`stderr of ${e.data.name}`);
    process.parentPort.postMessage({ logged: true });
  } else if (ask === 'peer') {
    // A port whose other end another utility process (or thread) holds: one says hello, the other answers.
    const [port] = e.ports;
    port.on('message', (m) => {
      if (m.data.hello) port.postMessage({ reply: `${e.data.name} got ${m.data.hello}` });
      else process.parentPort.postMessage({ peer: m.data.reply });
    });
    port.start();
    if (e.data.first) port.postMessage({ hello: e.data.name });
  } else if (ask === 'oom') {
    const keep = [];
    for (;;) keep.push(new Array(1e5).fill(keep.length)); // NOSONAR: allocates until the heap limit ends the thread (the oom probe)
  } else if (ask === 'exit') {
    process.exit(e.data.code);
  }
});
