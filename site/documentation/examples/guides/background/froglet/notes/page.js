const worker = new Worker('work.js');
worker.onmessage = (event) =>
  document.dispatchEvent(
      new MessageEvent('found', { data: event.data }));

window.froglet = {
  send(channel, text) { worker.postMessage(Number(text)); },
};
