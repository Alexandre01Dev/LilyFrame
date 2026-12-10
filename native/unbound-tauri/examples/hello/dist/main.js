// The page's side: a command answered by Rust (invoke), then an event sent by Rust (listen), then the time the app took
// to be usable, told to Rust (`ready`), which prints it.
(function () {
  const T = window.__TAURI_INTERNALS__;
  const say = (id, text) => { document.getElementById(id).textContent = text; };
  if (!T) { say('greeting', 'no __TAURI_INTERNALS__'); return; }
  const handler = T.transformCallback((e) => {
    say('event', 'event: ' + JSON.stringify(e.payload));
    T.invoke('ready', { greeting: document.getElementById('greeting').textContent, event: JSON.stringify(e.payload) });
  });
  T.invoke('plugin:event|listen', { event: 'hello-event', target: { kind: 'Any' }, handler })
    .then(() => T.invoke('greet', { name: 'FrogLight' }))
    .then((text) => { say('greeting', text); return T.invoke('ping_event'); })
    .catch((e) => { say('greeting', 'error: ' + e); T.invoke('ready', { greeting: 'error: ' + e, event: '' }); });
})();
