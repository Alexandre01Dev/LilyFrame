  // ---- The top layer: modal dialogs and popovers (HTML §4.11.4, §6.12), how they take and give back the focus, what
  // closes them (Escape through HTML's close watchers, a press outside: light dismiss), and what a modal dialog or the
  // `inert` attribute makes inert. Their boxes are the host's (`modal` and `popoverOpen`, hostProperty). ----

  const STATE_POPOVER_OPEN = 1 << 13, STATE_MODAL = 1 << 14;
  // The open ones, the last opened last (element ids): the modal dialogs; each open dialog, with what had the focus
  // before it ({ previous }, a wrapper); each popover shown ({ mode: its popover attribute's state, list: 'auto' or
  // 'hint', the list it closes with, '' for a manual one, invoker, previous: wrappers }).
  const modals = new Set();
  const dialogs = new Map();
  const popoverOpen = new Map();
  const popoverMoving = new Set(); // being shown or hidden, its events under way

  // The element around one in the flat tree: its slot, its parent, its shadow root's host. A select's list is in its
  // select (0895-select.js puts it in the body): the press on it is on what holds the select, inert as it is.
  function flatParent(id) {
    if (selectPopup?.panel && idOf(selectPopup.panel) === id) return selectPopup.id;
    const slot = findSlot(id);
    if (slot) return slot;
    const p = N.parent(id);
    if (p && N.kind(p) === 1) return p;
    const s = p ? shadowRoots.get(p) : undefined;
    return s ? s.host : 0;
  }
  function flatWithin(around, id) {
    for (let n = id; n; n = flatParent(n)) if (n === around) return true;
    return false;
  }
  // The elements in one, in the flat tree's order.
  function flatDescendants(id) {
    const out = [], stack = [];
    const push = (n) => {
      const root = shadowOf.get(n);
      let kids = !root && isHtml(n, 'slot') ? assignedNodesOf(n) : [];
      if (!kids.length) kids = childIds(root || n);
      for (let i = kids.length; i--;) if (N.kind(kids[i]) === 1) stack.push(kids[i]);
    };
    push(id);
    while (stack.length) {
      const n = stack.pop();
      out.push(n);
      push(n);
    }
    return out;
  }

  // The topmost modal dialog of an element's document: all of the document that is not in it is inert.
  function activeModal(doc) {
    let top = 0;
    for (const id of modals) if (N.owner(id) === doc) top = id;
    return top;
  }
  function isInert(id) {
    const modal = modals.size ? activeModal(N.owner(id)) : 0;
    for (let n = id; n; n = flatParent(n)) {
      if (getA(n, 'inert') !== null) return true;
      if (n === modal) return false;
    }
    return modal !== 0;
  }
  // What the pointer over an element is on: not an inert one, which it goes through. (Under a modal dialog, that dialog
  // for a popover above it, over its backdrop; the page's root when nothing of the dialog is there.)
  function pointerTarget(id) {
    if (!id || N.kind(id) !== 1 || !isInert(id)) return id;
    const doc = N.owner(id), modal = activeModal(doc);
    for (let n = id; n; n = flatParent(n)) {
      if (modal && popoverOpen.has(n)) return modal;
      if (!isInert(n)) return n;
    }
    const root = documentElementOf(doc);
    return root || id;
  }
  // Whether an element has a box that shows (as far as the host says).
  function isRendered(id) {
    if (layoutOf(id)?.none) return false;
    const v = getComputedStyle(wrap(id)).visibility;
    return v !== 'hidden' && v !== 'collapse';
  }

  // What a dialog or a popover that opens gives the focus: its first element with `autofocus`, else (`any`) its first
  // that takes it.
  function focusDelegate(id, any) {
    let first = 0;
    for (const e of flatDescendants(id)) {
      const wanted = getA(e, 'autofocus') !== null;
      if ((!wanted && (first || !any)) || !isFocusable(e) || !isRendered(e)) continue;
      if (wanted) return e;
      first = e;
    }
    return first;
  }
  function focusDialog(id) {
    const to = (getA(id, 'autofocus') !== null && id) || focusDelegate(id, true) || id;
    focusElement(isFocusable(to) ? to : 0);
  }
  // (What a dialog or a popover gives the focus is brought in view as it opens, not what has it back as it closes.)
  // What closed with the focus in it, given to nothing else: blurred once it shows no more, as Blink's focus fixup.
  function dropFocusIn(id) {
    if (!focused || !flatWithin(id, focused)) return;
    queueTask(() => { if (focused && flatWithin(id, focused) && (layoutOf(focused)?.none ?? true)) focusElement(0); });
  }

  // The toggle event of a dialog or a popover, in a task: one for the changes made before it (from the first's old state).
  const queuedToggles = new Map();
  function queueToggle(id, oldState, newState, source) {
    const waiting = queuedToggles.get(id);
    if (waiting) { oldState = waiting.oldState; waiting.off = true; }
    const entry = { oldState, off: false };
    queuedToggles.set(id, entry);
    // (Its wrapper held until then, its listeners with it.)
    const element = wrap(id);
    queueTask(() => {
      if (entry.off) return;
      if (queuedToggles.get(id) === entry) queuedToggles.delete(id);
      fireEvent(element, new ToggleEvent('toggle', { oldState, newState, source }));
    });
  }
  function beforeToggle(id, opens, source) {
    return fireEvent(wrap(id), new ToggleEvent('beforetoggle', { cancelable: opens, oldState: opens ? 'closed' : 'open', newState: opens ? 'open' : 'closed', source }));
  }

  // ---- Close watchers (HTML §6.13.2): what Escape closes, the last group first. What opened without the user acting in
  // between is one group, closed by one press, and only an act of theirs lets a page keep a dialog open once. ----
  const watched = { groups: [], allowed: 1, grows: true, acted: false };
  function watchClose(id) {
    unwatchClose(id);
    const { groups } = watched;
    if (groups.length < watched.allowed) groups.push([id]); else groups[groups.length - 1].push(id);
    watched.grows = true;
  }
  function unwatchClose(id) {
    if (watched.groups.length) watched.groups = watched.groups.map((g) => g.filter((x) => x !== id)).filter((g) => g.length);
  }
  // (07-window.js's noteActivation: a press, or a key other than Escape.)
  function noteCloseActivation() {
    if (watched.grows) { watched.allowed++; watched.grows = false; }
    watched.acted = true;
  }
  // The closedby attribute's state: an open modal dialog closes with Escape without one.
  function closedByOf(id) {
    const v = asciiLower(getA(id, 'closedby') ?? '');
    return v === 'any' || v === 'closerequest' || v === 'none' ? v : modals.has(id) ? 'closerequest' : 'none';
  }
  const closesByKey = (id) => popoverOpen.has(id) || closedByOf(id) !== 'none';
  // Escape: true when it closed (or asked) something.
  function closeWatched() {
    for (let i = watched.groups.length; i--;) {
      const group = watched.groups[i];
      if (!group.some(closesByKey)) {
        // (A dialog that is not modal and that Escape does not close is not in its way.)
        if (group.some((id) => modals.has(id))) return false;
        continue;
      }
      for (const id of [...group].reverse()) {
        if (popoverOpen.has(id)) { hidePopover(id, true, true, null); continue; }
        if (!closesByKey(id)) continue;
        const keeps = watched.acted && watched.groups.length < watched.allowed;
        if (!requestClose(id, undefined, null, keeps)) { watched.acted = false; break; }
      }
      if (watched.allowed > 1) watched.allowed--;
      return true;
    }
    return false;
  }

  // ---- Dialogs. ----

  function openDialog(id, modal, source) {
    const refuse = (why) => fail('InvalidStateError', `Failed to execute '${modal ? 'showModal' : 'show'}' on 'HTMLDialogElement': ${why}`);
    if (getA(id, 'open') !== null) {
      if (modals.has(id) === modal) return;
      throw refuse(modal ? 'The dialog is already open as a non-modal dialog, and therefore cannot be opened as a modal dialog.'
        : 'The dialog is already open as a modal dialog, and therefore cannot be opened as a non-modal dialog.');
    }
    if (modal && !isConnected(id)) throw refuse('The element is not in a Document.');
    if (popoverOpen.has(id)) {
      throw refuse(`The dialog is already open as a Popover, and therefore cannot be opened as a ${modal ? '' : 'non-'}modal dialog.`);
    }
    if (!beforeToggle(id, true, source)) return;
    // (Its handlers may have opened it, or taken it out.)
    if (getA(id, 'open') !== null || popoverOpen.has(id) || (modal && !isConnected(id))) return;
    queueToggle(id, 'closed', 'open', source);
    dialogs.delete(id);
    dialogs.set(id, { previous: focused ? wrap(focused) : null });
    setA(id, 'open', '');
    if (modal) {
      modals.delete(id);
      modals.add(id);
      N.setState(id, STATE_MODAL, true);
      hostProperty(id, 'modal', true);
    }
    watchClose(id);
    hidePopoversUntil(popoverAround(id, 'hint', 0) || popoverAround(id, 'auto', 0), false, true);
    focusDialog(id);
  }
  function endModal(id) {
    if (!modals.delete(id)) return;
    N.setState(id, STATE_MODAL, false);
    hostProperty(id, 'modal', false);
  }
  function closeDialog(id, result, source) {
    if (getA(id, 'open') === null) return;
    beforeToggle(id, false, source);
    if (getA(id, 'open') === null) return;
    queueToggle(id, 'open', 'closed', source);
    const modal = modals.has(id), previous = dialogs.get(id)?.previous;
    dialogs.delete(id);
    removeA(id, 'open');
    endModal(id);
    unwatchClose(id);
    if (result !== undefined && result !== null) control(id).returnValue = String(result);
    if (previous && (modal || (focused && flatWithin(id, focused)))) focusElement(idOf(previous), true);
    dropFocusIn(id);
    const element = wrap(id);
    queueTask(() => fireEvent(element, new Event('close')));
  }
  // The dialog asked to close (Escape, a press outside, requestClose()): false when its cancel event was cancelled.
  function requestClose(id, result, source, cancelable) {
    if (getA(id, 'open') === null) return true;
    if (!fireSimple(id, 'cancel', { cancelable })) return false;
    closeDialog(id, result, source);
    return true;
  }

  // ---- Popovers. ----

  function popoverMode(id) {
    const v = getA(id, 'popover');
    if (v === null || N.ns(id) !== 1) return null;
    const k = asciiLower(v);
    return k === '' || k === 'auto' ? 'auto' : k === 'hint' ? 'hint' : 'manual';
  }
  // Whether an element may be shown (or hidden, `shown`) as a popover now; `method`: the one that throws why not.
  function popoverReady(id, shown, method) {
    const no = (name, why) => { if (method) throw fail(name, `Failed to execute '${method}' on 'HTMLElement': ${why}`); return false; };
    if (popoverMode(id) === null) return no('NotSupportedError', 'Not supported on elements that are not popovers.');
    if (popoverOpen.has(id) !== shown) return false;
    if (!isConnected(id)) return no('InvalidStateError', 'Invalid on disconnected popover elements.');
    if (modals.has(id) && getA(id, 'open') !== null) return no('InvalidStateError', 'The dialog is already open as modal, and therefore cannot be opened as a popover.');
    return true;
  }
  const popoversIn = (list) => [...popoverOpen.keys()].filter((id) => popoverOpen.get(id).list === list);
  // The topmost popover of a list that holds an element or what opens it (its invoker): what it opens over.
  function popoverAround(id, list, invoker) {
    const open = popoversIn(list);
    if (!open.length) return 0;
    const at = (from) => {
      for (let n = from; n; n = flatParent(n)) {
        // (An auto popover is not nested in a hint.)
        if (n !== id && open.includes(n) && (popoverMode(id) !== 'auto' || popoverOpen.get(n).mode === 'auto')) return open.indexOf(n);
      }
      return -1;
    };
    return open[Math.max(at(flatParent(id)), at(invoker))] || 0;
  }
  // The popovers opened after `end` closed, the last first; all of them, the manual ones apart, without one (0).
  function hidePopoversUntil(end, refocus, events) {
    const hideIn = (list) => {
      for (const id of popoversIn(list).reverse()) {
        if (id === end) return;
        hidePopover(id, refocus, events, null);
      }
    };
    const list = popoverOpen.get(end)?.list;
    hideIn('hint');
    if (list !== 'hint') hideIn('auto');
  }
  function showPopover(id, invoker, method) {
    if (!popoverReady(id, false, method)) return;
    const source = invoker ? wrap(invoker) : null;
    const nested = popoverMoving.has(id);
    popoverMoving.add(id);
    try {
      if (!beforeToggle(id, true, source) || !popoverReady(id, false, method)) return;
      const mode = popoverMode(id);
      let list = '', first = false;
      if (mode !== 'manual') {
        list = mode;
        let around = mode === 'hint' ? popoverAround(id, 'hint', invoker) : 0;
        if (!around) {
          for (const h of popoversIn('hint').reverse()) hidePopover(h, false, !nested, null);
          around = popoverAround(id, 'auto', invoker);
          if (around) list = 'auto';
        }
        if (around || mode === 'auto') hidePopoversUntil(around, false, !nested);
        // (What closed may have changed it.)
        if (popoverMode(id) !== mode || !popoverReady(id, false, method)) return;
        first = !popoversIn('auto').length && !popoversIn('hint').length;
      }
      const entry = { mode, list, invoker: source, previous: first && focused ? wrap(focused) : null };
      popoverOpen.set(id, entry);
      if (list) watchClose(id);
      N.setState(id, STATE_POPOVER_OPEN, true);
      hostProperty(id, 'popoverOpen', true);
      if (isHtml(id, 'dialog')) focusDialog(id);
      else {
        const to = getA(id, 'autofocus') !== null ? id : focusDelegate(id, false);
        if (to) focusElement(to);
      }
      queueToggle(id, 'closed', 'open', source);
    } finally {
      if (!nested) popoverMoving.delete(id);
    }
  }
  // (`refocus`: the focus goes back from it to what had it before.)
  function hidePopover(id, refocus, events, source) {
    if (!popoverOpen.has(id)) return;
    const nested = popoverMoving.has(id);
    if (nested) events = false;
    popoverMoving.add(id);
    try {
      if (popoverOpen.get(id).list) hidePopoversUntil(id, refocus, events);
      if (events && popoverOpen.has(id)) {
        beforeToggle(id, false, source);
        if (popoverOpen.get(id)?.list) hidePopoversUntil(id, refocus, false);
      }
      const entry = popoverOpen.get(id);
      if (!entry) return;
      endPopover(id);
      if (events) queueToggle(id, 'open', 'closed', source);
      if (entry.previous && refocus && focused && flatWithin(id, focused)) focusElement(idOf(entry.previous), true);
      dropFocusIn(id);
    } finally {
      if (!nested) popoverMoving.delete(id);
    }
  }
  function endPopover(id) {
    popoverOpen.delete(id);
    unwatchClose(id);
    N.setState(id, STATE_POPOVER_OPEN, false);
    hostProperty(id, 'popoverOpen', false);
  }

  // ---- Their buttons (popovertarget; commandfor and command). ----

  // The element an attribute names, or that a script set (popoverTargetElement, commandForElement).
  const targetElements = new Map(); // button -> { attribute: element's wrapper }
  function attributeTarget(id, attr) {
    const name = getA(id, attr);
    if (name === null) return 0;
    const set = targetElements.get(id)?.[attr];
    if (set) return isConnected(idOf(set)) ? idOf(set) : 0;
    return name ? N.elements(N.root(id), 3, name)[0] || 0 : 0;
  }
  function targetProperty(cls, prop, attr) {
    Object.defineProperty(cls.prototype, prop, {
      get() { return wrap(attributeTarget(this[ID], attr)); },
      set(v) {
        if (v === null || v === undefined) { removeA(this[ID], attr); return; }
        if (!isElementId(idOf(v))) throw new TypeError(`Failed to set the '${prop}' property: The value is not of type 'Element'.`);
        setA(this[ID], attr, '');
        targetElements.set(this[ID], { ...targetElements.get(this[ID]), [attr]: v });
      },
      enumerable: true, configurable: true,
    });
  }
  targetProperty(G.HTMLButtonElement, 'popoverTargetElement', 'popovertarget');
  targetProperty(G.HTMLInputElement, 'popoverTargetElement', 'popovertarget');
  targetProperty(G.HTMLButtonElement, 'commandForElement', 'commandfor');
  const COMMANDS = ['show-popover', 'hide-popover', 'toggle-popover', 'show-modal', 'close', 'request-close'];
  function commandOf(id) {
    const v = getA(id, 'command') ?? '', k = asciiLower(v);
    return COMMANDS.includes(k) ? k : v.startsWith('--') ? v : '';
  }
  Object.defineProperty(G.HTMLButtonElement.prototype, 'command', {
    get() { return commandOf(this[ID]); },
    set(v) { setA(this[ID], 'command', String(v)); },
    enumerable: true, configurable: true,
  });
  // A button that commands an element submits no form unless it says so.
  const commands = (id) => getA(id, 'commandfor') !== null || getA(id, 'command') !== null;
  const CommandEvent = eventInterface('CommandEvent', Event, { command: '', source: null });
  function activateTarget(id) {
    const commanded = isHtml(id, 'button') ? attributeTarget(id, 'commandfor') : 0;
    if (commanded) return runCommand(id, commanded, commandOf(id));
    const target = attributeTarget(id, 'popovertarget');
    if (!target || popoverMode(target) === null) return;
    const action = asciiLower(getA(id, 'popovertargetaction') ?? '');
    const shown = popoverOpen.has(target);
    if (shown && action !== 'show') hidePopover(target, true, true, wrap(id));
    else if (!shown && action !== 'hide') showPopover(target, id);
  }
  function runCommand(id, target, command) {
    const popover = command.endsWith('-popover'), dialog = isHtml(target, 'dialog');
    if (!command || (!command.startsWith('--') && (popover ? popoverMode(target) === null : !dialog))) return;
    const source = wrap(id);
    if (!fireEvent(wrap(target), new CommandEvent('command', { cancelable: true, command, source })) || !isConnected(target)) return;
    const shown = popoverOpen.has(target), open = getA(target, 'open') !== null;
    const value = getA(id, 'value') ?? undefined;
    if (popover) {
      if (popoverMode(target) === null) return;
      if (shown && command !== 'show-popover') hidePopover(target, true, true, source);
      else if (!shown && command !== 'hide-popover') showPopover(target, id);
    } else if (command === 'show-modal') {
      if (!open && !shown) openDialog(target, true, source);
    } else if (command === 'close') closeDialog(target, value, source);
    else if (command === 'request-close' && open) requestClose(target, value, source, true);
  }

  // ---- Light dismiss: a press and its release outside of them close the auto and hint popovers, and a dialog with
  // closedby=any; before the page has the release's events, whether it cancelled the press's or not, as Blink. ----
  const pressed = { popover: 0, dialog: 0 };
  // The topmost popover a press is on: one that holds it, or one whose button does.
  function pressedPopover(id) {
    if (!popoverOpen.size) return 0;
    const open = [...popoversIn('auto'), ...popoversIn('hint')];
    let top = -1, inOne = false;
    for (let n = id; n; n = flatParent(n)) {
      if (!inOne && open.includes(n)) { inOne = true; top = Math.max(top, open.indexOf(n)); }
      if (isHtml(n, 'button') || isHtml(n, 'input')) {
        top = Math.max(top, open.indexOf(attributeTarget(n, 'popovertarget')), open.indexOf(attributeTarget(n, 'commandfor')));
      }
    }
    return open[top] || 0;
  }
  // (0 on a modal dialog's backdrop.)
  function pressedDialog(id, x, y) {
    for (let n = id; n; n = flatParent(n)) {
      if (!isHtml(n, 'dialog') || getA(n, 'open') === null) continue;
      if (n === id && modals.has(n)) {
        const r = boxOf(n);
        if (x < r.left || x > r.right || y < r.top || y > r.bottom) return 0;
      }
      return n;
    }
    return 0;
  }
  function pressStarts(id, x, y) {
    pressed.popover = pressedPopover(id);
    pressed.dialog = pressedDialog(id, x, y);
  }
  function pressEnds(id, x, y) {
    const popover = pressedPopover(id), dialog = pressedDialog(id, x, y);
    if (popover === pressed.popover && popoverOpen.size) hidePopoversUntil(popover, false, true);
    if (dialog !== pressed.dialog) return;
    // (Those the page's markup has open are under those its scripts opened.)
    const all = N.elements(mainDocument, 1, 'dialog').filter((d) => getA(d, 'open') !== null && !dialogs.has(d));
    const top = [...all, ...dialogs.keys()].pop();
    if (top && top !== dialog && closedByOf(top) === 'any') requestClose(top, undefined, null, true);
  }

  // ---- What the tree's changes do to them. ----
  {
    const previousAttribute = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previousAttribute(e, local, ns, old, value);
      if (ns !== null) return;
      if (local === 'popover') {
        if (popoverOpen.has(e) && popoverOpen.get(e).mode !== popoverMode(e)) hidePopover(e, true, true, null);
      } else if (local === 'popovertarget' || local === 'commandfor') targetElements.delete(e);
      else if (local === 'open' && value === null && dialogs.has(e) && !modals.has(e)) {
        dialogs.delete(e);
        unwatchClose(e);
      }
    };
    const previousDisconnected = disconnectedSteps;
    // Out of the page they are open no more, without an event (a dialog keeps its `open` attribute).
    disconnectedSteps = (id) => {
      previousDisconnected(id);
      if (popoverOpen.has(id)) endPopover(id);
      if (dialogs.delete(id)) { endModal(id); unwatchClose(id); }
    };
    // Moved with its state (moveBefore): the host has the node anew.
    const previousConnected = connectedSteps;
    connectedSteps = (id) => {
      previousConnected(id);
      if (popoverOpen.has(id)) hostProperty(id, 'popoverOpen', true);
      if (modals.has(id)) hostProperty(id, 'modal', true);
    };
  }
