// A utility process's module (js-flags.test.cjs forks it): it says the V8 flags it was started with and what they did.
import v8 from 'node:v8';

process.parentPort.on('message', () => {
  // (Enough short-lived objects for the young generation to grow to its largest.)
  let keep = [];
  for (let i = 0; i < 2e6; i++) {
    keep.push({ i });
    if (keep.length > 1e5) keep = [];
  }
  const young = v8.getHeapSpaceStatistics().find((s) => s.space_name === 'new_space');
  process.parentPort.postMessage({ execArgv: process.execArgv, gc: typeof globalThis.gc, youngMB: young.space_size / 1048576 });
  process.exit(0);
});
