  // ---- Full screen (the Fullscreen API, and the older names Chromium still answers to). An element fills the page's
  // window while the main process has the window fill the screen; both end together, whoever ends them: the page, Escape,
  // the window's own button, the element taken out. Of the main document only: an iframe's page is told it may not. ----
  /* global connectedSteps:writable, disconnectedSteps:writable */

  const STATE_FULLSCREEN = 1 << 15;
  // The elements in full screen, each over the ones before it.
  const fullscreens = [];
  // What waits for the window's answer: { on, id, element, done, refused }.
  let fullscreenWaits = [];
  // Whether the window fills the screen for this page.
  let fullscreenWindow = false;
  const fullscreenAllowed = (doc) => !realmParent && !workerOptions && doc === N.main() && hostCall('window.fullscreen', '?') === '1';
  const fullscreenTop = () => fullscreens[fullscreens.length - 1] || 0;

  // What a tree shows as its element in full screen: that element, or the host its shadow tree is in.
  function fullscreenIn(root) {
    for (let id = fullscreenTop(); id;) {
      const r = N.root(id);
      if (r === root) return wrap(id);
      id = shadowRoots.get(r)?.host ?? 0;
    }
    return null;
  }

  function requestFullscreen(id, element) {
    const refuse = (why) => {
      queueTask(() => fireEvent(isConnected(id) ? element : wrap(N.owner(id)), new Event('fullscreenerror', { bubbles: true, composed: true })));
      return Promise.reject(new TypeError(why));
    };
    if (!isConnected(id)) return refuse('Element is not connected');
    if (popoverOpen.has(id) || isHtml(id, 'dialog')) return refuse('The element cannot be shown in full screen');
    if (!fullscreenAllowed(N.owner(id))) return refuse('fullscreen is not supported');
    if (fullscreenTop() === id) return Promise.resolve();
    // (In full screen already, a page may show another element of it without a gesture: the window does not change.)
    if (fullscreenWindow) { enterFullscreen(id); return changedFullscreen([element]); }
    if (!transientActivation()) return refuse('Permissions check failed');
    consumeActivation();
    if (hostCall('window.fullscreen', '1') !== '1') return refuse('Permissions check failed');
    return new Promise((done, refused) => { fullscreenWaits.push({ on: true, id, element, done, refused }); });
  }
  function exitFullscreen() {
    if (!fullscreens.length) return Promise.reject(new TypeError('Document not active'));
    if (fullscreens.length > 1) return changedFullscreen([wrap(leaveFullscreen(fullscreens.length - 1))]);
    hostCall('window.fullscreen', '0');
    return new Promise((done, refused) => { fullscreenWaits.push({ on: false, done, refused }); });
  }

  function enterFullscreen(id) {
    const at = fullscreens.indexOf(id);
    if (at >= 0) leaveFullscreen(at);
    fullscreens.push(id);
    N.setState(id, STATE_FULLSCREEN, true);
    hostProperty(id, 'fullscreen', true);
  }
  function leaveFullscreen(at) {
    const [id] = fullscreens.splice(at, 1);
    N.setState(id, STATE_FULLSCREEN, false);
    hostProperty(id, 'fullscreen', false);
    return id;
  }
  // Its events, then its promise, before the next picture: the page laid out at its new size by then.
  function changedFullscreen(elements) {
    return new Promise((done) => {
      requestAnimationFrame(() => {
        for (const e of elements) {
          const id = idOf(e);
          fireEvent(isConnected(id) ? e : wrap(N.main()), new Event('fullscreenchange', { bubbles: true, composed: true }));
        }
        done();
      });
    });
  }

  // The main process's word on the window: { t: 'fullscreen', on } (09-host.js's deliverPlugin).
  function windowFullscreen(on) {
    const waits = fullscreenWaits;
    fullscreenWaits = [];
    fullscreenWindow = on;
    const changed = [];
    if (on) {
      for (const w of waits) {
        if (w.on && isConnected(w.id)) { enterFullscreen(w.id); changed.push(w.element); }
      }
      // (What asked for it went meanwhile.)
      if (!fullscreens.length) hostCall('window.fullscreen', '0');
    } else {
      while (fullscreens.length) changed.push(wrap(leaveFullscreen(fullscreens.length - 1)));
    }
    const told = changed.length ? changedFullscreen(changed) : Promise.resolve();
    for (const w of waits) {
      if (w.on === on && (!on || isConnected(w.id))) told.then(w.done);
      else if (w.on) {
        queueTask(() => fireEvent(isConnected(w.id) ? w.element : wrap(N.main()), new Event('fullscreenerror', { bubbles: true, composed: true })));
        w.refused(new TypeError('Permissions check failed'));
      } else w.done();
    }
  }

  // Escape, before the page has it: Chromium's window leaves full screen by itself.
  function escapeFullscreen() {
    if (!fullscreens.length && !fullscreenWaits.some((w) => w.on)) return false;
    hostCall('window.fullscreen', '0');
    return true;
  }
  // An element taken out of the page, with what holds it.
  {
    const previousDisconnected = disconnectedSteps;
    disconnectedSteps = (id) => {
      previousDisconnected(id);
      const at = fullscreens.indexOf(id);
      if (at < 0) return;
      changedFullscreen([wrap(leaveFullscreen(at))]);
      if (!fullscreens.length) hostCall('window.fullscreen', '0');
    };
    // Moved with its state (moveBefore): the host has the node anew.
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (fullscreens.includes(id)) hostProperty(id, 'fullscreen', true);
    };
  }

  {
    const element = Element.prototype, doc = Document.prototype;
    const method = (on, name, value) => Object.defineProperty(on, name, { value, writable: true, enumerable: true, configurable: true });
    const getter = (on, name, get) => Object.defineProperty(on, name, { get, enumerable: true, configurable: true });
    method(element, 'requestFullscreen', function requestFullscreen_() { return requestFullscreen(this[ID], this); });
    for (const name of ['webkitRequestFullscreen', 'webkitRequestFullScreen']) method(element, name, function () { requestFullscreen(this[ID], this).catch(() => {}); });
    method(doc, 'exitFullscreen', function exitFullscreen_() { return exitFullscreen(); });
    for (const name of ['webkitExitFullscreen', 'webkitCancelFullScreen']) method(doc, name, function () { exitFullscreen().catch(() => {}); });
    getter(doc, 'fullscreenElement', function () { return fullscreenIn(this[ID]); });
    for (const name of ['webkitFullscreenElement', 'webkitCurrentFullScreenElement']) getter(doc, name, function () { return fullscreenIn(this[ID]); });
    for (const name of ['fullscreenEnabled', 'webkitFullscreenEnabled']) getter(doc, name, function () { return fullscreenAllowed(this[ID]); });
    for (const name of ['fullscreen', 'webkitIsFullScreen']) getter(doc, name, function () { return fullscreenIn(this[ID]) !== null; });
    getter(ShadowRoot.prototype, 'fullscreenElement', function () { return fullscreenIn(this[ID]); });
    // (Safari's own names on a video, which Chromium has too.)
    const video = G.HTMLVideoElement.prototype;
    for (const name of ['webkitEnterFullscreen', 'webkitEnterFullScreen']) method(video, name, function () { requestFullscreen(this[ID], this).catch(() => {}); });
    for (const name of ['webkitExitFullscreen', 'webkitExitFullScreen']) method(video, name, function () { if (fullscreenTop() === this[ID]) exitFullscreen().catch(() => {}); });
    getter(video, 'webkitSupportsFullscreen', function () { return fullscreenAllowed(N.owner(this[ID])); });
    getter(video, 'webkitDisplayingFullscreen', function () { return fullscreenTop() === this[ID]; });
  }
