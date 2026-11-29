// A utility process's module (utility.test.cjs forks it): it answers on its parent port and on the ports it is given.
import { MessageChannelMain } from 'electron';

process.parentPort.on('message', (e) => {
  if (e.ports.length) {
    const [port] = e.ports;
    port.on('message', (m) => port.postMessage({ doubled: m.data * 2 }));
    port.start();
    return;
  }
  if (e.data === 'exit') process.exit(3);
  process.parentPort.postMessage({
    echo: e.data,
    type: process.type,
    args: process.argv.slice(2),
    channel: typeof MessageChannelMain,
    utility: process.env.UNBOUND_ELECTRON_UTILITY,
  });
});
