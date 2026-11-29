// A utility process's module that listens late, as a big module evaluated long after the fork: what the main process
// posted meanwhile must wait for it (Electron's parent port starts on its first 'message' listener), and a message after
// a `once` waits for the next listener (the port pauses when its last listener goes).
await new Promise((resolve) => setTimeout(resolve, 300));
process.parentPort.once('message', (first) => {
  process.parentPort.postMessage({ first: first.data });
  setTimeout(() => {
    process.parentPort.on('message', (e) => {
      process.parentPort.postMessage({ later: e.data });
      if (e.data === 'exit') process.exit(0);
    });
  }, 200);
});
