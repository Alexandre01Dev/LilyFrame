  // ---- An iframe's page sent elsewhere: by its own scripts, links and forms, by the page around it (its window's
  // `location`, a link or a form aimed at it), by those it may reach further off. ----
  // Each is a page of a world of the host's, which carries what is asked to it and judges who may (`frame.go`; its
  // goes.rs): the page asked keeps its document until the next one is there, so nothing of this happens inside a call.
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global sendsForm:writable */

  // A page by the way to it, as messages have it (09-host.js's farWindow): `up` pages out, then in by the serials `down`;
  // or `node`, an iframe of this page.
  const OWN_PAGE = { __proto__: null, up: 0, down: '', node: 0 };
  const pageBy = (up, down, node = 0) => ({ __proto__: null, up, down, node });
  const postFields = (post) => post ? ',"post":{"type":' + hostString(post.type) + ',"body":' + hostString(post.body) + '}' : '';
  // `how`: replace, reload, policy (a link's or a form's own referrer policy), post ({ type, body in base64 }), form.
  // The host's word: 'goes'; 'nobody', a page it does not have (yet); 'refused', this page may not; 'stays', the app keeps
  // it (asked first of a page still read, which is read no further once it goes).
  function askToGo(way, url, how) {
    let request = '{"up":' + way.up + ',"down":' + hostString(way.down);
    if (way.node) {
      const h = N.hostId(way.node);
      if (numberIsNaN(h)) return 'nobody';
      request += ',"node":' + h;
    }
    request += ',"url":' + hostString(url);
    for (const k of ['replace', 'reload', 'form']) if (how[k]) request += ',"' + k + '":true';
    if (way === OWN_PAGE && beingRead()) request += ',"reading":true';
    if (how.policy) request += ',"policy":' + hostString(how.policy);
    request += postFields(how.post);
    return hostCall('frame.go', request + '}');
  }
  // Whether the host shows what is at `url` in an iframe: an address of the web in a page from the web, an empty page, a
  // data: URL. The others go as they always did (a mail address, an app's page linking to the web: `navigate`).
  const shownInFrame = (url) => isWebAddress(url) ? shared.network === true : /^(?:about:blank|data:)/i.test(url);
  const isScriptAddress = (url) => /^javascript:/i.test(url);
  // This page's iframe sent somewhere. One put in just now is not in the host's page yet: asked again until it is.
  function sendFrame(iframe, url, how) {
    if (askToGo(pageBy(0, '', iframe), url, how) !== 'nobody') return;
    const since = realNow(), entry = frames.get(iframe);
    const again = () => {
      if (frames.get(iframe) === entry && askToGo(pageBy(0, '', iframe), url, how) === 'nobody' && realNow() - since < FRAME_UNKNOWN) addInternalTimer(again, 8);
    };
    addInternalTimer(again, 0);
  }
  // `location` of an iframe's window written by this page: from this page's address, to where the iframe's attributes do
  // not say (a browser leaves its `src` as it is).
  function sendFrameTo(iframe, url, how) {
    if (!hostGoes || N.owner(iframe) !== mainDocument) { setA(iframe, 'src', String(url)); return; }
    const href = new URL(String(url), documentBaseURL(mainDocument)).href;
    if (isScriptAddress(href) && frames.get(iframe)?.crossOrigin) refusedNavigation(href);
    sendFrame(iframe, href, how);
  }
  // (A script for a page of another origin among them: it would run there.)
  function refusedNavigation(href) {
    blockedNavigation(href);
    throw new DOMException(`Failed to set the 'href' property on 'Location': The current window does not have permission to navigate the target frame to '${href}'.`, 'SecurityError');
  }
  // An about:blank or srcdoc page this world runs (086-frames.js's realizeFrame) that sends itself elsewhere.
  function sendOwnFrame(doc, url, how) {
    for (const [iframe, f] of frames) if (f.doc === doc && hostGoes) { sendFrame(iframe, url, how); return true; }
    return false;
  }
  if (!shared.sendDocument) {
    shared.sendDocument = (doc, url, how) => {
      for (const n of Object.keys(shared.pages.all)) if (shared.pages.all[n].sendDocument(doc, url, how)) return true;
      return false;
    };
  }
  // The page of a window around this one, or beside it. One this page may not send is a SecurityError, as Chromium's.
  function sendWindow(way, url, how) {
    const href = new URL(String(url), documentBaseURL(mainDocument)).href;
    const answer = hostGoes ? askToGo(way, href, how) : 'refused';
    if (answer !== 'refused') return;
    if (hostGoes) refusedNavigation(href);
    blockedNavigation(href);
  }
  // A window's `location` for a page of another origin: written, never read.
  const farLocationOf = (way) => crossOriginObject('Location', {
    href: { set: (url) => sendWindow(way, url, {}) },
    replace: { value: function replace(url) { sendWindow(way, url, { replace: true }); } },
  });

  // The page a link's or a form's `target` names (HTML's rules for choosing a navigable): this one, one around it, an
  // iframe of this page or of one around it; null for none, which a new window would be.
  function pageNamed(target) {
    const name = asciiLower(target);
    if (name === '' || name === '_self') return OWN_PAGE;
    if (name === '_blank') return null;
    if (name === '_parent') return frameWorld ? pageBy(1, '') : OWN_PAGE;
    if (name === '_top') return frameWorld ? pageBy(pageAncestors.length || 1, '') : OWN_PAGE;
    if (frameName === target) return OWN_PAGE;
    for (const e of N.elements(mainDocument, 1, 'iframe')) if (N.getAttr(e, 'name') === target && frames.has(e)) return pageBy(0, '', e);
    if (!frameWorld) return null;
    for (let up = 1; up <= pageAncestors.length; up++) {
      const found = up === 1 ? hostCall('frame.find', target) : hostCall('frame.out', up + '\n' + target);
      if (typeof found !== 'string' || found === '') continue;
      const [serial, relation] = found.split('\n');
      return relation === 'self' ? OWN_PAGE : relation === 'in' ? pageBy(up - 1, '') : pageBy(up, serial);
    }
    return null;
  }
  // The target of a link or a form: its own (`own`), else its document's `<base target>`.
  function targetOf(id, own) {
    if (own !== null && own !== undefined) return own;
    const base = N.elements(N.owner(id), 0, '').find((e) => isHtml(e, 'base') && N.getAttr(e, 'target') !== null);
    return base ? N.getAttr(base, 'target') : '';
  }
  // A link or a form that goes to `way`: said in the console when it may not.
  function followTo(way, href, how) {
    if (way === OWN_PAGE) { navigate(href, false, how); return; }
    let url;
    try { url = new URL(href, documentBaseURL(mainDocument)).href; } catch { return; }
    if (way.node) sendFrame(way.node, url, how);
    else if (askToGo(way, url, how) === 'refused') blockedNavigation(url);
  }

  // Forms in or aimed at an iframe go through frame.go. For the window itself an opted-in host receives
  // a navigation instead of the preload's trusted lilyframe:form event. Never use both paths for one submission.
  // (Its `referrerpolicy` says nothing, as in Chromium: only a link has one.)
  const saidOf = (form, submitter) => (k, own) => (submitter ? N.getAttr(submitter, 'form' + k) : null) ?? N.getAttr(form, k) ?? own;
  const pairsOf = (data) => {
    const lines = (s) => s.replace(/\r\n?|\n/g, '\r\n');
    return [...data].map(([k, v]) => [lines(k), typeof v === 'string' ? lines(v) : v.name]);
  };
  const dataOf = (form, submitter) => new FormData(wrap(form), submitter ? wrap(submitter) : undefined);
  sendsForm = (form, submitter) => {
    if (!hostGoes) return false;
    const of = saidOf(form, submitter);
    const target = targetOf(form, of('target', null)), way = pageNamed(target);
    if (way === null) return hostForms;
    const windowForm = way === OWN_PAGE && !frameWorld;
    if (windowForm && !hostForms) return false;
    const method = asciiLower(of('method', 'get')), type = asciiLower(of('enctype', ''));
    if (windowForm && (method === 'dialog' || (method === 'post' && (type === 'multipart/form-data' || type === 'text/plain')))) return true;
    let url;
    try { url = new URL(of('action', '') || currentURL(), documentBaseURL(mainDocument)); } catch { return true; }
    if (windowForm && (url.protocol !== 'https:' || !isConnected(form))) return true;
    if (!isWebAddress(url.href)) return false;
    const data = dataOf(form, submitter), how = { __proto__: null, form: true, policy: policyToGo(form) };
    const pairs = () => pairsOf(data);
    if (method !== 'post') url.search = new URLSearchParams(pairs()).toString();
    else {
      const body = type === 'multipart/form-data' ? extractBody(data)
        : type === 'text/plain' ? { type, bytes: new TextEncoderImpl().encode(pairs().map(([k, v]) => `${k}=${v}\r\n`).join('')) }
          : { type: 'application/x-www-form-urlencoded', bytes: new TextEncoderImpl().encode(new URLSearchParams(pairs()).toString()) };
      how.post = { type: body.type, body: base64Of(body.bytes) };
    }
    if (windowForm) navigate(url.href, false, how, true);
    else followTo(way, url.href, how);
    return true;
  };
  // A form of an application's own page: what it holds goes in its address, and that page opens. A file takes no body: what
  // a `post` holds is dropped there, as in Chromium. (A page of the web's: a script's address alone, which runs in the page. The
  // others are its browser's to send.)
  followForm = (form, submitter) => {
    if (!isConnected(form)) return;
    const of = saidOf(form, submitter), method = asciiLower(of('method', 'get'));
    if (method === 'dialog') return;
    let url;
    try { url = new URL(of('action', '') || currentURL(), documentBaseURL(N.owner(form))); } catch { return; }
    if (networkPage && !isScriptAddress(url.href)) return;
    if (method === 'post') {
      if (isWebAddress(url.href)) { hostCall('console', ['warn', `A form was not sent to ${url.origin}: a page of an application posts with fetch().`]); return; }
    } else if (!isScriptAddress(url.href)) {
      const query = new URLSearchParams(pairsOf(dataOf(form, submitter))).toString();
      url.search = url.protocol === 'mailto:' ? query.replace(/\+/g, '%20') : query;
    }
    followAddress(form, url.href, of('target', null));
  };

  // `contentWindow`, the same object wherever its iframe goes: each document has a window of its own here, of this origin
  // or not, which this one stands for. It goes with its iframe: one put back in the page is another.
  const steadyWindows = new Map(); // iframe id -> its window
  function windowOf(iframe) {
    const entry = frames.get(iframe);
    if (entry === undefined) return null;
    if (!hostGoes || frameScripts) return entry.window;
    const known = steadyWindows.get(iframe);
    // (To the scripts of the other pages of this world, its window itself: in it, `parent.frames[0] === window`.)
    // (And one of another origin is, to a page beside it, the window that page knows it by: what it posts is from itself.)
    const caller = callerPage();
    if (caller !== null) {
      if (entry.page) return entry.window;
      if (entry.crossOrigin && frameOf(caller)) return caller.siblingAt(N.elements(mainDocument, 1, 'iframe').indexOf(iframe)) ?? entry.window;
    }
    if (known !== undefined) return known;
    let last = entry, proxy;
    const now = (k) => {
      if (steadyWindows.get(iframe) === proxy) last = frames.get(iframe) ?? last;
      if (last.unopened && !readUnopened.has(k)) openFrame(iframe);
      return last.window;
    };
    const target = {};
    // (What it is asked of itself is itself; a property that is not this target's is configurable, as a proxy must say.)
    const same = (v) => v !== undefined && v !== null && (v === last.window || v === last.proxy) ? proxy : v;
    proxy = new Proxy(target, {
      get(t, k) { return same(Reflect.get(now(k), k)); },
      set(t, k, v) { return Reflect.set(now(k), k, v); },
      has(t, k) { return Reflect.has(now(k), k); },
      deleteProperty(t, k) { return Reflect.deleteProperty(now(), k); },
      defineProperty(t, k, d) {
        if (!Reflect.defineProperty(now(), k, d)) return false;
        if (d.configurable === false) Reflect.defineProperty(t, k, d);
        return true;
      },
      getOwnPropertyDescriptor(t, k) {
        const d = Reflect.getOwnPropertyDescriptor(now(k), k);
        if (d === undefined) return Reflect.getOwnPropertyDescriptor(t, k);
        if ('value' in d) d.value = same(d.value);
        const mine = Reflect.getOwnPropertyDescriptor(t, k);
        d.configurable = !(mine !== undefined && !mine.configurable);
        return d;
      },
      ownKeys(t) {
        const keys = new Set(Reflect.ownKeys(now()));
        for (const k of Reflect.ownKeys(t)) keys.add(k);
        return [...keys];
      },
      getPrototypeOf() { return Reflect.getPrototypeOf(now()); },
      setPrototypeOf(t, p) { return p === Reflect.getPrototypeOf(now()); },
      preventExtensions() { return false; },
    });
    steadyWindows.set(iframe, proxy);
    standIns.set(proxy, () => now('window'));
    return proxy;
  }
  // The host's word that an iframe of this page shows another document now: this world's idea of it made again, and its
  // `load` once that one has loaded. What it is: this origin's (its address), or another's.
  function frameWent(iframe) {
    if (!frames.has(iframe)) return;
    const here = hostCall('frame.here', '' + N.hostId(iframe));
    // (A page of this world came in it by itself: `frameCame`.)
    if (sharesWorld && typeof here === 'string' && here !== '') { awaitPage(iframe); return; }
    loadFrame(iframe, false, typeof here === 'string' && here !== '' ? here : null);
  }
