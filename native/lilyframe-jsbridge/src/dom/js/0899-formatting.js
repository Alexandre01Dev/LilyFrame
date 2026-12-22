  // ---- Bold, italic and underlined text in an editing host: the commands bold, italic and underline, and the user's keys
  // for them. As Blink does it (its record: tests_formatting.txt): `<b>`, `<i>`, `<u>` around what is selected, one with
  // the same element beside it; taken back, what said it goes and stays around what was not selected. At a caret the next
  // text typed has it. ----

  const FORMATS = {
    bold: { tags: ['b', 'strong'], property: 'font-weight', shorthand: '', has: (v) => v === 'bold' || v === 'bolder' || +v >= 600, off: 'normal', input: 'formatBold' },
    italic: { tags: ['i', 'em'], property: 'font-style', shorthand: '', has: (v) => v === 'italic' || v.startsWith('oblique'), off: 'normal', input: 'formatItalic' },
    // (Not inherited: a line drawn under an element's text is not taken away by one inside it.)
    underline: { tags: ['u'], property: 'text-decoration-line', shorthand: 'text-decoration', has: (v) => v.includes('underline'), off: '', input: 'formatUnderline' },
  };
  const formatStyles = (id) => (getA(id, 'style') ? parseDeclarations(getA(id, 'style')) : []);
  const ofFormat = (f, name) => name === f.property || name === f.shorthand;
  // What an element says itself of a format: true, false, or null for nothing.
  function saysFormat(f, id) {
    if (N.ns(id) !== 1) return null;
    const own = formatStyles(id).findLast((d) => ofFormat(f, d[0]));
    return own ? f.has(own[1]) : f.tags.includes(localNameOf(id)) || null;
  }
  // Whether the text of an element has it.
  function hasFormat(f, id) {
    const inherited = f.off !== '';
    if (inherited && id && N.kind(id) === 1) {
      const v = computedStyle(id).getPropertyValue(f.property);
      if (v) return f.has(v);
    }
    for (let n = id; n && N.kind(n) === 1; n = N.parent(n)) {
      const said = saysFormat(f, n);
      if (said || (said === false && inherited)) return said;
      if (!inherited && f.has(computedStyle(n).getPropertyValue(f.property))) return true;
    }
    return false;
  }

  const isShown = (host, id) => {
    const data = N.string(id, 3), p = N.parent(id);
    if (data === '' || !editStyle(p).space || /[^ \t\n\r\f]/.test(data)) return data !== '';
    // (Between two paragraphs, as a page's source has it.)
    const apart = (n) => !n || (N.kind(n) === 1 && !isHtml(n, 'br') && editStyle(n).block);
    if ((p === host || editStyle(p).block) && apart(N.prev(id)) && apart(N.next(id))) return false;
    const run = paragraphOf(host, id, 0).runs.find((r) => r.id === id);
    return !!run && !!run.map && run.map.length > 0;
  };
  // The texts, line breaks and boxes between two boundary points, a text of which only a part is there too.
  function leavesBetween(host, [sn, so], [en, eo]) {
    const out = [];
    if (sn === en && so === eo) return out;
    let n = N.kind(sn) === 3 ? (so < nodeLength(sn) ? sn : nodeAfter(host, sn, true)) : N.childAt(sn, so) || nodeAfter(host, sn, true);
    while (n && !(n === en && eo === 0) && comparePoints(N.parent(n), indexOf(n), en, eo) < 0) {
      const kind = N.kind(n), whole = kind !== 1 || isAtom(n) || isHtml(n, 'br');
      if (kind === 3 ? isShown(host, n) : kind === 1 && whole && !isIsland(n)) out.push(n);
      n = nodeAfter(host, n, whole);
    }
    return out;
  }

  const moveAll = (from, parent, before) => { for (const c of childIds(from)) putNode(c, parent, before); };
  // An element made again without what says a format in it (the new one); gone when nothing else is left of it (0).
  function unsayFormat(host, f, id) {
    let made = 0;
    const tagged = f.tags.includes(localNameOf(id));
    const styles = formatStyles(id), kept = styles.filter((d) => !ofFormat(f, d[0]));
    const others = N.attrCount(id) - (getA(id, 'style') === null ? 0 : 1);
    const parent = N.parent(id);
    if (others === 0 && kept.length === 0 && (tagged || isHtml(id, 'span'))) {
      moveAll(id, parent, id);
    } else {
      made = tagged ? newElement(host, 'span') : cloneId(id, false, N.owner(id));
      if (tagged) for (let i = 0; i < N.attrCount(id); i++) if (!N.attrAt(id, i, 0)) setA(made, N.attrAt(id, i, 2), N.attrAt(id, i, 3));
      if (kept.length < styles.length) { if (kept.length) setA(made, 'style', serializeDeclarations(kept)); else removeA(made, 'style'); }
      putNode(made, parent, id);
      moveAll(id, made, 0);
    }
    takeNode(id);
    return made;
  }
  function sameElement(a, b) {
    if (!b || N.kind(b) !== 1 || N.ns(b) !== N.ns(a) || localNameOf(a) !== localNameOf(b) || N.attrCount(a) !== N.attrCount(b)) return false;
    for (let i = 0; i < N.attrCount(a); i++) if (N.getAttrNS(b, N.attrAt(a, i, 0), N.attrAt(a, i, 2)) !== N.attrAt(a, i, 3)) return false;
    return true;
  }
  // The siblings `first` to `last` put in `shell`, which is one with an element like it on either side.
  function surround(shell, first, last) {
    if (!N.parent(first)) return;
    putNode(shell, N.parent(first), first);
    for (let n = first, next; n; n = next) { next = n === last ? 0 : N.next(n); putNode(n, shell, 0); }
    const after = N.next(shell), before = N.prev(shell);
    if (sameElement(shell, after)) { moveAll(after, shell, 0); takeNode(after); }
    if (sameElement(shell, before)) { moveAll(shell, before, 0); takeNode(shell); }
  }
  const alike = (id) => { const copy = cloneId(id, false, N.owner(id)); removeA(copy, 'id'); return copy; };
  function formatShell(host, f, on) {
    if (on) return newElement(host, f.tags[0]);
    if (!f.off) return 0;
    const span = newElement(host, 'span');
    setA(span, 'style', `${f.property}: ${f.off};`);
    return span;
  }

  // What is between two boundary points given a format, or it taken away; the texts, breaks and boxes that are (none: null).
  function applyFormat(host, [sn, so], [en, eo], f, on) {
    const cut = [0, 0]; // the texts cut in two at the ends: the element right around them is, when it says the format
    if (N.kind(en) === 3 && eo > 0 && eo < nodeLength(en)) { splitText(en, eo); cut[1] = en; }
    if (N.kind(sn) === 3 && so > 0 && so < nodeLength(sn)) {
      const rest = splitText(sn, so);
      if (en === sn) { if (cut[1]) cut[1] = rest; en = rest; eo -= so; }
      [sn, so] = [cut[0] = rest, 0];
    }
    const leaves = leavesBetween(host, [sn, so], [en, eo]);
    if (!leaves.some((n) => N.kind(n) === 3 || !isHtml(n, 'br'))) return null;
    const chosen = new Set(leaves);
    // (Asked before the page is changed, once for each: a style read after a change is the whole page's again.)
    const blocks = new Map(), hidden = new Map();
    const inline = (n) => { if (N.kind(n) !== 1) return true; if (!blocks.has(n)) blocks.set(n, editStyle(n).block); return !blocks.get(n); };
    const shown = (n) => { if (!hidden.has(n)) hidden.set(n, !isShown(host, n)); return !hidden.get(n); };
    for (let n of leaves) while ((n = N.parent(n)) && n !== host && !blocks.has(n)) inline(n);
    // How much of a node is selected: 2 all that is shown of it, 1 a part, 0 nothing, -1 nothing is shown.
    const share = (n) => {
      if (N.kind(n) !== 1 || isAtom(n) || isHtml(n, 'br')) return chosen.has(n) ? 2 : N.kind(n) === 3 ? (shown(n) ? 0 : -1) : N.kind(n) === 1 ? 0 : -1;
      let all = -1;
      for (let c = N.first(n); c; c = N.next(c)) { const s = share(c); if (s >= 0) all = all < 0 || all === s ? s : 1; }
      return all;
    };
    cut.forEach((text, end) => {
      const p = text && N.parent(text);
      if (p && p !== host && inline(p) && saysFormat(f, p) !== null) splitAt(host, N.parent(p), [p, indexOf(text) + end]);
    });
    // What says it around each of them, or the contrary, from the outside in: what is not selected keeps it.
    for (const leaf of leaves) {
      // (As many times as there may be elements around it: a custom element could say it again each time.)
      for (let turn = 0; turn < 512; turn++) {
        let top = 0;
        for (let n = N.parent(leaf); n && n !== host && inline(n); n = N.parent(n)) if (saysFormat(f, n) !== null) top = n;
        if (!top) break;
        const said = saysFormat(f, top);
        if (share(top) !== 2) {
          if (said === on) break;
          const keep = (parent) => {
            for (const c of childIds(parent)) {
              const s = N.parent(c) === parent ? share(c) : -1;
              if (s === 1) keep(c);
              else if (s === 0 && !isHtml(c, 'br')) { const shell = said && f.tags.includes(localNameOf(top)) ? alike(top) : formatShell(host, f, said); if (shell) surround(shell, c, c); }
            }
          };
          keep(top);
        }
        const made = unsayFormat(host, f, top);
        if (made) blocks.set(made, blocks.get(top));
      }
    }
    // Around each run of siblings that are selected whole, from the outermost element that is.
    const last = leaves[leaves.length - 1], runs = [];
    let n = leaves[0];
    for (let p = N.parent(n); p !== host && inline(p) && share(p) === 2; p = N.parent(p)) n = p;
    while (n && comparePoints(N.parent(n), indexOf(n), N.parent(last), indexOf(last)) <= 0) {
      const s = share(n);
      if (s !== 2 || !inline(n)) { n = nodeAfter(host, n, s <= 0); continue; }
      let first = n, end = n;
      for (let c = N.next(n); c && inline(c) && (share(c) === 2 || share(c) < 0); c = N.next(c)) if (share(c) === 2) end = c;
      n = nodeAfter(host, end, true);
      // (Inside an element that is alone, as Blink puts it.)
      while (first === end && N.kind(first) === 1 && !isAtom(first) && N.first(first)) { end = N.last(first); first = N.first(first); }
      runs.push([first, end]);
    }
    for (const [first, end] of runs.filter(([first]) => hasFormat(f, N.parent(first)) !== on)) {
      const shell = formatShell(host, f, on);
      if (shell) surround(shell, first, end);
    }
    return leaves;
  }

  // What the next text typed at the caret is to be, until the caret moves.
  const formatsWanted = () => { selectionSteps(); return picked.next || {}; };
  // Whether what is selected has a format: where it starts, on macOS, all of it elsewhere; at a caret, the text before it.
  function selectionHasFormat(host, name) {
    const f = FORMATS[name], wants = formatsWanted(), s = pickedState();
    if (name in wants) return wants[name];
    if (!collapsedState(s)) {
      const leaves = leavesBetween(host, [s.sn, s.so], [s.en, s.eo]);
      if (leaves.length) return (lilyMacintosh ? leaves.slice(0, 1) : leaves).every((n) => hasFormat(f, N.parent(n)));
    }
    const [n] = leftmost(host, intoText(caretIn([s.sn, s.so])));
    return hasFormat(f, N.kind(n) === 3 ? N.parent(n) : n);
  }
  function formatSelection(name) {
    const host = caretHost();
    if (!host || editMode(host) !== 'rich') return false;
    const f = FORMATS[name], s = pickedState();
    if (!leavesBetween(host, [s.sn, s.so], [s.en, s.eo]).some((n) => N.kind(n) === 3 || !isHtml(n, 'br'))) {
      if (askInput(host, f.input, null, [staticRange([s.sn, s.so], [s.en, s.eo])]) && caretHost() === host) picked.next = { ...formatsWanted(), [name]: !selectionHasFormat(host, name) };
      return true;
    }
    return edit(f.input, {
      change(now, a, b) {
        const leaves = applyFormat(now, a, b, f, !selectionHasFormat(now, name));
        if (!leaves) return null;
        const [first, last] = [leaves[0], leaves[leaves.length - 1]];
        pick(...(N.kind(first) === 3 ? [first, 0] : [N.parent(first), indexOf(first)]), ...(N.kind(last) === 3 ? [last, nodeLength(last)] : [N.parent(last), indexOf(last) + 1]));
        return null;
      },
    });
  }
  // The text just typed before a place, given what was asked of it; the caret after it.
  function formatTyped(host, wants, [id, end], length) {
    if (N.kind(id) !== 3 || end < length) return [id, end];
    let from = [id, end - length], to = [id, end];
    for (const name of Object.keys(wants)) {
      if (hasFormat(FORMATS[name], N.parent(from[0])) === wants[name]) continue;
      const leaves = applyFormat(host, from, to, FORMATS[name], wants[name]);
      if (!leaves) break;
      const last = leaves[leaves.length - 1];
      from = [leaves[0], 0];
      to = [last, nodeLength(last)];
    }
    return to;
  }
  // A format's state where the user types, null where it cannot be given; undefined for another command.
  function formatState(command) {
    if (!Object.hasOwn(FORMATS, command)) return undefined;
    const host = caretHost();
    return host && editMode(host) === 'rich' ? selectionHasFormat(host, command) : null;
  }
