  // ---- The selection (https://w3c.github.io/selection-api/) and the editing of `contenteditable` elements: the caret, what
  // the user's keys, text and presses do in one, each change asked first (`beforeinput`) and told after (`input`). ----
  // The selection is the DOM's: a live range and a direction. What the user selects in the page's other text is the
  // host's (`__lily_selection` gives it); what a script or an edit selects is sent to the host, which draws it (`dsel`).

  // `up`: at the end of its line, not the next's start; `next`: what the next text typed there is to be ({ bold: true, … }).
  // `loose`: by the pointer on macOS, where it has no direction: what extends it moves the end on its side.
  const picked = { range: null, direction: 'none', goal: null, up: false, next: null, loose: false };
  const NOTHING = '';
  // As the page was last told of it (selectionchange), and the host.
  const pickedTold = { snapshot: NOTHING, queued: false, sent: '{"o":"dsel"}', host: false };
  // (While it goes into a text control: the control tells it, not the document.)
  let pickedInto = false;
  // The selection's boundary points; null when it is empty (its range out of the document too).
  function pickedState() {
    if (!picked.range) return null;
    const s = rangeState.get(picked.range);
    return shadowIncludingRoot(s.sn) === N.main() ? s : null;
  }
  const collapsedState = (s) => s.sn === s.en && s.so === s.eo;
  const pickedEnds = (s) => (picked.direction === 'backward' ? [s.en, s.eo, s.sn, s.so] : [s.sn, s.so, s.en, s.eo]);
  // selectionchange: once for all that moved it before its task, on the document.
  function selectionSteps() {
    if (!picked.range && pickedTold.snapshot === NOTHING) return;
    const s = pickedState();
    const now = s ? `${s.sn} ${s.so} ${s.en} ${s.eo} ${picked.direction}` : NOTHING;
    if (now === pickedTold.snapshot) return;
    pickedTold.snapshot = now;
    picked.next = null;
    if (pickedTold.queued || pickedInto) return;
    pickedTold.queued = true;
    queueTask(() => {
      pickedTold.queued = false;
      fireEvent(documentObject, new Event('selectionchange'));
    });
  }
  function pickRange(range, direction) {
    picked.range = range;
    picked.direction = range ? direction : 'none';
    picked.goal = null;
    picked.up = false;
    picked.loose = false;
    undoing.typing = false;
    selectionSteps();
  }
  // The selection from one boundary point to another, in either order.
  function pick(an, ao, fn = an, fo = ao) {
    const back = comparePoints(an, ao, fn, fo) > 0;
    const r = new Range();
    Object.assign(rangeState.get(r), back ? { sn: fn, so: fo, en: an, eo: ao } : { sn: an, so: ao, en: fn, eo: fo });
    fileRange(r);
    pickRange(r, back ? 'backward' : 'forward');
  }
  // A script's: an editing host it is in takes the focus, as Blink's SetFocusedNodeIfNeeded.
  function pickByScript(...points) {
    pick(...points);
    const s = pickedState();
    const host = s && editingHost(s.sn);
    if (host && focused !== host && !(focused && N.contains(host, focused)) && isFocusable(host)) focusElement(host, true);
  }
  function selectionPoint(node, offset) {
    const id = rangeNode(node);
    if (N.kind(id) === 10) throw fail('InvalidNodeTypeError', 'A doctype is not a boundary.');
    offset = Number(offset) >>> 0;
    if (offset > nodeLength(id)) throw fail('IndexSizeError', 'The offset is out of range.');
    return [id, offset];
  }
  const inPage = (id) => shadowIncludingRoot(id) === N.main();
  class Selection {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); }
    get anchorNode() { const s = pickedState(); return s ? wrapBoundary(pickedEnds(s)[0]) : null; }
    get anchorOffset() { const s = pickedState(); return s ? pickedEnds(s)[1] : 0; }
    get focusNode() { const s = pickedState(); return s ? wrapBoundary(pickedEnds(s)[2]) : null; }
    get focusOffset() { const s = pickedState(); return s ? pickedEnds(s)[3] : 0; }
    get baseNode() { return this.anchorNode; }
    get baseOffset() { return this.anchorOffset; }
    get extentNode() { return this.focusNode; }
    get extentOffset() { return this.focusOffset; }
    get isCollapsed() { const s = pickedState(); return !s || collapsedState(s); }
    get rangeCount() { return pickedState() ? 1 : 0; }
    get type() { const s = pickedState(); return !s ? 'None' : collapsedState(s) ? 'Caret' : 'Range'; }
    get direction() { const s = pickedState(); return !s || collapsedState(s) ? 'none' : picked.direction; }
    getRangeAt(i) {
      if ((Number(i) >>> 0) !== 0 || !pickedState()) throw fail('IndexSizeError', 'The index is out of range.');
      return picked.range;
    }
    addRange(range) {
      if (!(range instanceof Range)) throw new TypeError("Failed to execute 'addRange' on 'Selection': parameter 1 is not of type 'Range'.");
      if (pickedState() || !inPage(rangeState.get(range).sn)) return;
      const s = rangeState.get(range);
      pickByScript(s.sn, s.so, s.en, s.eo);
      picked.range = range;
    }
    removeRange(range) {
      if (!(range instanceof Range)) throw new TypeError("Failed to execute 'removeRange' on 'Selection': parameter 1 is not of type 'Range'.");
      if (range !== picked.range || !pickedState()) throw fail('NotFoundError', 'The range is not the selection\'s.');
      pickRange(null);
    }
    removeAllRanges() { pickRange(null); }
    empty() { pickRange(null); }
    collapse(node, offset = 0) {
      if (node === null || node === undefined) { pickRange(null); return; }
      const [id, at] = selectionPoint(node, offset);
      if (inPage(id)) pickByScript(id, at);
    }
    setPosition(node, offset = 0) { this.collapse(node, offset); }
    collapseToStart() {
      const s = pickedState();
      if (!s) throw fail('InvalidStateError', 'The selection is empty.');
      pickByScript(s.sn, s.so);
    }
    collapseToEnd() {
      const s = pickedState();
      if (!s) throw fail('InvalidStateError', 'The selection is empty.');
      pickByScript(s.en, s.eo);
    }
    extend(node, offset = 0) {
      const id = rangeNode(node);
      if (!inPage(id)) return;
      const s = pickedState();
      if (!s) throw fail('InvalidStateError', 'The selection is empty.');
      const [, at] = selectionPoint(node, offset);
      const [an, ao] = pickedEnds(s);
      if (N.root(an) !== N.root(id)) pickByScript(id, at);
      else pickByScript(an, ao, id, at);
    }
    setBaseAndExtent(anchorNode, anchorOffset, focusNode, focusOffset) {
      const [an, ao] = selectionPoint(anchorNode, anchorOffset);
      const [fn, fo] = selectionPoint(focusNode, focusOffset);
      if (!inPage(an) || !inPage(fn)) return;
      if (N.root(an) !== N.root(fn)) pickByScript(fn, fo);
      else pickByScript(an, ao, fn, fo);
    }
    selectAllChildren(node) {
      const [id] = selectionPoint(node, 0);
      if (inPage(id)) pickByScript(id, 0, id, N.childCount(id));
    }
    deleteFromDocument() {
      if (!pickedState()) return;
      picked.range.deleteContents();
      selectionSteps();
    }
    containsNode(node, allowPartialContainment = false) {
      const id = rangeNode(node);
      const s = pickedState();
      if (!s || N.root(id) !== N.root(s.sn)) return false;
      const p = N.parent(id);
      if (!p) return false;
      if (allowPartialContainment) return picked.range.intersectsNode(node);
      const i = indexOf(id);
      return comparePoints(p, i, s.sn, s.so) >= 0 && comparePoints(p, i + 1, s.en, s.eo) <= 0;
    }
    // The selection moved (`move`) or its focus alone (`extend`) by a unit of text.
    modify(alter = '', direction = '', granularity = '') {
      const s = pickedState();
      alter = asciiLower(String(alter));
      direction = asciiLower(String(direction));
      granularity = asciiLower(String(granularity));
      if (!s || !['move', 'extend'].includes(alter) || !['forward', 'backward', 'left', 'right'].includes(direction)) return;
      if (!['character', 'word', 'line', 'sentence', 'paragraph', 'lineboundary', 'sentenceboundary', 'paragraphboundary', 'documentboundary'].includes(granularity)) return;
      moveSelection(alter === 'extend', direction === 'forward' || direction === 'right' ? 1 : -1, granularity);
    }
    getComposedRanges() {
      const s = pickedState();
      return s ? [new StaticRange({ startContainer: wrapBoundary(s.sn), startOffset: s.so, endContainer: wrapBoundary(s.en), endOffset: s.eo })] : [];
    }
    toString() {
      // (Blink's is the text shown: a field's selected text while it has the focus.)
      if (focused && isEdited(focused) && !isHtml(focused, 'select')) {
        const type = localNameOf(focused) === 'input' ? inputType(focused) : '';
        if (type !== 'password' && isTextField(focused)) return fieldText(focused).slice(...selectionOf(focused));
      }
      return selectedText();
    }
  }
  Object.defineProperty(Selection.prototype, Symbol.toStringTag, { value: 'Selection', configurable: true });
  let selection = null;
  function getSelection() {
    if (!selection) { allowConstruct++; try { selection = new Selection(); } finally { allowConstruct--; } }
    return selection;
  }

  // The clipboard's data as a script holds it (what clipboardData makes, 09-host.js: text only).
  class DataTransfer {
    constructor() { return clipboardData(null); }
  }
  Object.defineProperty(DataTransfer.prototype, Symbol.toStringTag, { value: 'DataTransfer', configurable: true });

  // ---- What is edited: the editing host, its blocks, the text of a paragraph. ----

  // What `contenteditable` makes of a node: 'rich', 'plain' (plaintext-only) or '' (not edited).
  function editMode(id) {
    for (let n = id; n; n = N.parent(n)) {
      const v = N.kind(n) === 1 && N.ns(n) === 1 ? getA(n, 'contenteditable') : null;
      if (v === null) continue;
      const k = asciiLower(v);
      if (k === '' || k === 'true') return 'rich';
      if (k === 'plaintext-only') return 'plain';
      if (k === 'false') return '';
    }
    return designed(id) ? 'rich' : '';
  }
  const designed = (id) => !!documents.get(N.kind(id) === 9 ? id : N.owner(id))?.designMode;
  // The outermost element edited around a node (the editing host), 0 where nothing is.
  function editingHost(id) {
    let host = 0;
    for (let n = id; n; n = N.parent(n)) {
      const v = N.kind(n) === 1 && N.ns(n) === 1 ? getA(n, 'contenteditable') : null;
      if (v === null) continue;
      const k = asciiLower(v);
      if (k === '' || k === 'true' || k === 'plaintext-only') host = n;
      else if (k === 'false') return host;
    }
    return designed(id) ? bodyOf(N.owner(id)) || host : host;
  }
  // The editing host the user types in: the one with the selection and the focus.
  function caretHost() {
    const s = picked.range && pickedState();
    const host = s ? editingHost(s.sn) : 0;
    if (!host) return 0;
    if (designed(host)) return focused && isEdited(focused) ? 0 : host;
    if (!focused || !(focused === host || N.contains(host, focused)) || isEdited(focused)) return 0;
    return host;
  }
  // A part of what is edited that is not: `contenteditable=false` in an editing host, moved over and deleted whole.
  function islandOf(host, id) {
    let island = 0;
    for (let n = id; n && n !== host; n = N.parent(n)) if (N.kind(n) === 1 && isIsland(n)) island = n;
    return island;
  }
  const isIsland = (id) => { const v = getA(id, 'contenteditable'); return v !== null && asciiLower(v) === 'false'; };
  const ATOMS = new Set(['img', 'video', 'audio', 'canvas', 'iframe', 'embed', 'object', 'input', 'textarea', 'select', 'button', 'meter', 'progress', 'hr']);
  const isAtom = (id) => N.ns(id) !== 1 || ATOMS.has(localNameOf(id)) || isIsland(id);

  // An element's display, and how its white space is kept, until the tree changes.
  const editStyles = { version: -1, of: new Map() };
  function editStyle(id) {
    const v = N.version();
    if (editStyles.version !== v) { editStyles.version = v; editStyles.of.clear(); }
    let s = editStyles.of.get(id);
    if (!s) {
      const c = computedStyle(id);
      const display = c.getPropertyValue('display'), space = c.getPropertyValue('white-space');
      s = {
        none: display === 'none', block: display !== '' && !/^(inline|contents|none|ruby)/.test(display),
        // (`space`: runs of white space are one space; `lines`: a line feed is a new line.)
        space: !/pre|break-spaces/.test(space) || /pre-line|preserve-breaks/.test(space), lines: /pre|break-spaces/.test(space),
        out: /absolute|fixed/.test(c.getPropertyValue('position')),
      };
      editStyles.of.set(id, s);
    }
    return s;
  }
  function blockOf(host, id) {
    let n = N.kind(id) === 1 ? id : N.parent(id);
    // (0: a page's callback moved it out of the host.)
    while (n && n !== host && !editStyle(n).block) n = N.parent(n);
    return n || host;
  }

  // The paragraph a boundary point of `host` is in, what is between two blocks' edges or `<br>`s: `text`, its characters as
  // shown (an atom is U+FFFC), `runs`, where they are in the tree, `at`, the point's index in it. `from` and `to` are the
  // `<br>` or the block before and after it (null: its block's edge).
  const ATOM = '\uFFFC';
  const COLLAPSED = /[ \t\n\r\f]/;
  function paragraphOf(host, node, offset) {
    const block = blockOf(host, node);
    let runs = [], at = null, from = null, last = null;
    const ended = (to) => {
      const p = { host, block, runs, at, from, to };
      runs = [];
      from = to;
      const found = at !== null;
      // (After a last `<br>` there is no line: the point is on the line that ends there.)
      if (found && p.runs.length === 0 && !to && last) { last.at = [last.runs.length, 0]; return last; }
      last = to && to.br ? p : null;
      return found ? p : null;
    };
    const walk = (n) => {
      let k = 0;
      for (let c = N.first(n); c; c = N.next(c), k++) {
        if (n === node && k === offset) at = [runs.length, 0];
        const kind = N.kind(c);
        if (kind === 3) {
          const data = N.string(c, 3);
          if (c === node) at = [runs.length, offset];
          if (data !== '') runs.push({ id: c, text: data, style: editStyle(n) });
          else if (c === node) runs.push({ id: c, text: '', style: editStyle(n) });
        } else if (kind === 1) {
          if (isHtml(c, 'br')) {
            const p = ended({ br: c });
            if (p) return p;
            continue;
          }
          const style = editStyle(c);
          if (style.none || (style.out && isIsland(c))) continue;
          if (isAtom(c)) {
            if (style.block) { const p = ended({ block: c }); if (p) return p; }
            runs.push({ id: c, atom: true });
            if (style.block) { const p = ended({ block: c }); if (p) return p; }
          } else if (style.block) {
            const p = ended({ block: c });
            if (p) return p;
          } else {
            const p = walk(c);
            if (p) return p;
          }
        }
      }
      if (n === node && offset >= k && at === null) at = [runs.length, 0];
      return null;
    };
    const p = walk(block) || ended(null) || { host, block, runs: [], at: [0, 0], from: null, to: null };
    return shownText(p);
  }
  // A paragraph's characters as shown: white space collapsed where its text's style collapses it.
  function shownText(p) {
    let text = '', spaced = true, collapsedEnd = null, at = -1;
    const [atRun, atOffset] = p.at;
    p.runs.forEach((run, k) => {
      run.start = text.length;
      if (k === atRun && (run.atom || atOffset === 0)) at = text.length;
      if (run.atom) {
        text += ATOM;
        spaced = false;
        collapsedEnd = null;
      } else if (!run.style.space) {
        run.map = null;
        if (k === atRun) at = text.length + atOffset;
        text += run.text;
        if (run.text) { spaced = false; collapsedEnd = null; }
      } else {
        const map = [];
        let out = '';
        for (let i = 0; i < run.text.length; i++) {
          if (k === atRun && i === atOffset) at = text.length + out.length;
          const c = run.text[i];
          if (!COLLAPSED.test(c) || (c === '\n' && run.style.lines)) { out += c; map.push(i); spaced = c === '\n'; collapsedEnd = null; }
          else if (!spaced) { out += ' '; map.push(i); spaced = true; collapsedEnd = run; }
        }
        if (k === atRun && atOffset >= run.text.length) at = text.length + out.length;
        run.map = map;
        text += out;
      }
      run.end = text.length;
    });
    // (The white space that ends the paragraph is not shown.)
    if (collapsedEnd) {
      collapsedEnd.map.pop();
      for (const run of p.runs) { run.start = Math.min(run.start, text.length - 1); run.end = Math.min(run.end, text.length - 1); }
      text = text.slice(0, -1);
    }
    p.text = text;
    p.at = at < 0 || at > text.length ? text.length : at;
    return p;
  }
  // The boundary point of a paragraph's index: after the character before it, as Blink's canonical position.
  function pointAt(p, i) {
    const inside = (run) => (run.map ? (i > run.start ? run.map[i - run.start - 1] + 1 : run.map[0] ?? 0) : i - run.start);
    let run = p.runs.find((r) => !r.atom && i > r.start && i <= r.end) || p.runs.find((r) => !r.atom && r.start === i);
    if (run) return [run.id, inside(run)];
    run = p.runs.find((r) => r.end === i) || p.runs.find((r) => r.start === i);
    if (run) return [N.parent(run.id), indexOf(run.id) + (run.end === i ? 1 : 0)];
    const edge = p.to ? p.to.br || p.to.block : 0;
    if (edge) return [N.parent(edge), indexOf(edge)];
    return [p.block, p.from ? N.childCount(p.block) : 0];
  }

  // What text segments into: a page's changed Intl is not asked.
  const TextSegmenter = typeof Intl === 'object' && typeof Intl.Segmenter === 'function' ? Intl.Segmenter : null;
  const segmentWith = TextSegmenter && TextSegmenter.prototype.segment;
  const segmenters = {};
  function segmentsOf(text, granularity) {
    const s = segmenters[granularity] ||= new TextSegmenter('en', { granularity });
    return [...segmentWith.call(s, text)];
  }
  const invisible = (c) => c === '\uFEFF' || c === '\u200B' || c === '\u2060';
  const simple = (c) => c < '\u0300';
  // The user's character after index `i` of a text, and before it: how long it is.
  function characterAfter(text, i) {
    if (i + 1 >= text.length || (simple(text[i]) && simple(text[i + 1]) && text[i] !== '\r')) return Math.min(1, text.length - i);
    if (!TextSegmenter) return charAfter(text, i);
    return segmentsOf(text.slice(i, i + 64), 'grapheme')[0].segment.length;
  }
  function characterBefore(text, i) {
    if (i <= 1 || (simple(text[i - 1]) && text[i - 1] !== '\n')) return Math.min(1, i);
    if (!TextSegmenter) return charBefore(text, i);
    return segmentsOf(text.slice(Math.max(0, i - 64), i), 'grapheme').pop().segment.length;
  }
  // The next place the caret stops at in a paragraph; -1: past its edge.
  function stopFrom(text, i, step) {
    if (step > 0) {
      while (i < text.length && invisible(text[i])) i++;
      return i === text.length ? -1 : i + characterAfter(text, i);
    }
    while (i > 0 && invisible(text[i - 1])) i--;
    return i === 0 ? -1 : i - characterBefore(text, i);
  }
  const wordsOf = (text) => (TextSegmenter ? segmentsOf(text, 'word') : [...text.matchAll(/[\p{L}\p{N}_]+|[^\p{L}\p{N}_]+/gu)].map((m) => ({ segment: m[0], index: m.index })));
  // A word away, as Chromium: on macOS here, elsewhere `wordOrSigns`.
  // (macOS: forward to the end of a word or of a run of signs, back to its start, white space passed on the way. Cut in
  // the whole text: the caret within `it's` is in one word. A sign after a mark or a sign goes on the run, as there.)
  const isLetter = (c) => /[\p{L}\p{Nd}]/u.test(c), isSign = (c) => /[\p{P}\p{S}\p{Cs}]/u.test(c), isBlank = (c) => /[^\S\n\u3000]/.test(c);
  function wordFrom(text, i, step) {
    if (!lilyMacintosh) return wordOrSigns(text, i, step);
    if (i === (step > 0 ? text.length : 0)) return -1;
    const cuts = wordsOf(text).map((s) => s.index);
    if (step > 0) return cuts.find((p) => p > i && (isSign(text[p]) ? isLetter(text[p - 1]) : !isBlank(text[p - 1]))) ?? text.length;
    return cuts.findLast((p) => p > 0 && p < i && !isBlank(text[p]) && !(isSign(text[p]) && isSign(text[p - 1]))) ?? 0;
  }
  // As Chromium on Windows and Linux: forward past the word or the signs there and the white space after, back past the
  // white space and to the start of the word or the signs before.
  function wordOrSigns(text, i, step) {
    if (i === (step > 0 ? text.length : 0)) return -1;
    const rest = step > 0 ? text.slice(i) : text.slice(0, i).trimEnd();
    if (!rest) return 0;
    const signs = (step > 0 ? /^[^\p{L}\p{N}\p{M}_\s]+/u : /[^\p{L}\p{N}\p{M}_\s]+$/u).exec(rest);
    let run = signs ? signs[0] : '';
    if (!signs && (step < 0 || !/^\s/.test(rest))) {
      const words = wordsOf(rest), word = words[step > 0 ? 0 : words.length - 1].segment;
      // (`a.b` is one word to who cuts them, three stops to the caret.)
      run = (step > 0 ? /^[\p{L}\p{N}\p{M}_'\u2019]+/u : /[\p{L}\p{N}\p{M}_'\u2019]+$/u).exec(word)?.[0] ?? word;
    }
    if (step < 0) return rest.length - run.length;
    let to = i + run.length;
    while (to < text.length && /\s/.test(text[to])) to++;
    return to;
  }
  function wordAround(text, i) {
    if (!text) return [0, 0];
    const k = Math.min(i, text.length - 1);
    let [from, to] = [k, k + 1];
    if (/\s/.test(text[k])) {
      while (from > 0 && /\s/.test(text[from - 1])) from--;
      while (to < text.length && /\s/.test(text[to])) to++;
      return [from, to];
    }
    const s = wordsOf(text).find((w) => k >= w.index && k < w.index + w.segment.length);
    return s ? [s.index, s.index + s.segment.length] : [from, to];
  }

  // In tree order: the node after `n` in `top` (not in what it holds: `over`), and the one before.
  function nodeAfter(top, n, over) {
    if (!over && N.first(n)) return N.first(n);
    while (n && n !== top && !N.next(n)) n = N.parent(n);
    return n && n !== top ? N.next(n) : 0;
  }
  function nodeBefore(top, n) {
    if (n === top) return 0;
    const p = N.prev(n);
    if (!p) return N.parent(n) === top ? 0 : nodeBefore(top, N.parent(n));
    return p;
  }
  // The first place for the caret from a node on in tree order (`step` 1; -1: the last one, back from it), null for none.
  function placeFrom(host, n, step) {
    while (n) {
      const kind = N.kind(n);
      let over = kind !== 1;
      if (kind === 3) {
        const data = N.string(n, 3), style = editStyle(N.parent(n));
        const first = style.space ? data.search(/[^ \t\n\r\f]/) : 0;
        if (data !== '' && first >= 0 && !editStyle(N.parent(n)).none) return step > 0 ? [n, first] : [n, style.space ? data.replace(/[ \t\n\r\f]+$/, '').length : data.length];
      } else if (kind === 1) {
        const style = editStyle(n);
        if (isHtml(n, 'br')) return [N.parent(n), indexOf(n)];
        if (style.none || (style.out && isIsland(n))) over = true;
        else if (isAtom(n)) return [N.parent(n), indexOf(n) + (step > 0 ? 0 : 1)];
      }
      if (step > 0) n = nodeAfter(host, n, over);
      else n = !over && N.last(n) ? N.last(n) : nodeBefore(host, n);
    }
    return null;
  }
  const firstPlace = (host) => (N.first(host) ? placeFrom(host, N.first(host), 1) : null) || [host, 0];
  const lastPlace = (host) => (N.last(host) ? placeFrom(host, N.last(host), -1) : null) || [host, 0];
  // The place past a paragraph's edge: the next one's start, the one before's end.
  function placeBeyond(p, step) {
    const edge = step > 0 ? p.to : p.from;
    if (step > 0) return placeFrom(p.host, edge ? edge.br ? nodeAfter(p.host, edge.br, true) : edge.block : p.block === p.host ? 0 : nodeAfter(p.host, p.block, true), 1);
    return placeFrom(p.host, edge ? edge.br || edge.block : p.block === p.host ? 0 : nodeBefore(p.host, p.block), -1);
  }
  // A boundary point moved by a character, a word or to its paragraph's edge; null when it cannot go further.
  function pointFrom(host, node, offset, step, unit) {
    const p = paragraphOf(host, node, offset);
    let i;
    if (unit === 'paragraphboundary') i = step > 0 ? p.text.length : 0;
    else if (unit === 'word') i = wordFrom(p.text, p.at, step);
    else i = stopFrom(p.text, p.at, step);
    if (i >= 0) return pointAt(p, i);
    const next = placeBeyond(p, step);
    return next && unit === 'word' ? pointFrom(host, ...next, step, unit) || next : next;
  }

  // ---- The places of the caret in the page as it is laid out (the host's questions). ----

  // A boundary point as the host knows it: in a text ('t', an offset in it), before or after a node ('b', 'a') or in an
  // empty element ('e').
  function hostPlace(node, offset) {
    const place = (kind, id, at) => { const h = N.hostId(id); return numberIsNaN(h) ? null : [kind, h, at]; };
    if (N.kind(node) === 3) return place('t', node, offset);
    if (N.kind(node) !== 1) return null;
    const child = N.childAt(node, offset), before = offset > 0 ? N.childAt(node, offset - 1) : 0;
    const text = (n, last) => {
      while (n && N.kind(n) === 1 && !isAtom(n)) n = last ? N.last(n) : N.first(n);
      return n && N.kind(n) === 3 ? n : 0;
    };
    const t = child ? text(child, false) : 0;
    if (t) return place('t', t, 0);
    const b = before ? text(before, true) : 0;
    if (b) return place('t', b, nodeLength(b));
    if (child && N.kind(child) === 1) return isAtom(child) || !N.first(child) ? place('b', child, 0) : hostPlace(child, 0);
    if (before && N.kind(before) === 1) return isHtml(before, 'br') ? place('b', before, 0) : isAtom(before) || !N.first(before) ? place('a', before, 0) : hostPlace(before, N.childCount(before));
    return place('e', node, 0);
  }
  // The boundary point the host names.
  function pointOfPlace(place) {
    if (!Array.isArray(place)) return null;
    const id = N.byHostId(+place[1]);
    if (!id) return null;
    if (place[0] === 't') return N.kind(id) === 3 ? [id, Math.min(nodeLength(id), place[2] >>> 0)] : null;
    if (place[0] === 'e') return [id, 0];
    const p = N.parent(id);
    return p ? [p, indexOf(id) + (place[0] === 'a' ? 1 : 0)] : null;
  }
  // Where the caret is drawn at a boundary point: a rectangle of no width, null where the host cannot say.
  function caretRect(node, offset, up = false) {
    if (!isConnected(node)) return null;
    forceLayout();
    const place = hostPlace(node, offset);
    const r = place && hostJson('edit.rect', JSON.stringify([...place, up]));
    return Array.isArray(r) ? new DOMRect(r[0], r[1], 0, r[2]) : null;
  }
  // The place of `host` (0: of the page) nearest a point of the viewport; `step`: on the line above (-1) or below (1) the
  // point's height only. { node, offset, up }, null for none.
  function placeAtPoint(x, y, host, step = 0) {
    forceLayout();
    const h = host ? N.hostId(host) : 0;
    if (numberIsNaN(h)) return null;
    const r = hostJson('edit.at', JSON.stringify([+x || 0, +y || 0, step, h]));
    const at = pointOfPlace(r);
    if (!at) return null;
    const island = host ? islandOf(host, at[0]) : 0;
    if (!island) return { node: at[0], offset: at[1], up: !!r[3] };
    const box = boxOf(island);
    return { node: N.parent(island), offset: indexOf(island) + (x > box.left + box.width / 2 ? 1 : 0), up: false };
  }

  // ---- Moving. ----

  function moveSelection(extend, step, unit) {
    const s = pickedState();
    if (!s) return false;
    const [an, ao, fn, fo] = extend && picked.loose ? (step > 0 ? [s.sn, s.so, s.en, s.eo] : [s.en, s.eo, s.sn, s.so]) : pickedEnds(s);
    // (Outside an editing host, in the page's text: as if the body were one.)
    const host = editingHost(s.sn) || bodyOf(N.main());
    if (!host || !N.contains(host, fn) && host !== fn) return false;
    let to = null, goal = null, up = false;
    // (To a line's or a paragraph's end from a selection: from its edge that way on macOS, as from its focus elsewhere.)
    const [bn, bo] = extend || !lilyMacintosh || collapsedState(s) ? [fn, fo] : step > 0 ? [s.en, s.eo] : [s.sn, s.so];
    // A selection left by a character, not extended, is left at its edge.
    if (!extend && unit === 'character' && !collapsedState(s)) to = step > 0 ? [s.en, s.eo] : [s.sn, s.so];
    else if (unit === 'line') {
      const [n, o] = extend || collapsedState(s) ? [fn, fo] : step > 0 ? [s.en, s.eo] : [s.sn, s.so];
      const r = caretRect(n, o, picked.up);
      if (r) {
        goal = picked.goal ?? r.left;
        const next = placeAtPoint(goal, step > 0 ? r.bottom : r.top, host, step);
        if (next) { to = [next.node, next.offset]; up = next.up; }
        // (No line further: to the first one's start, or the last one's end, as on macOS.)
        else to = step > 0 ? lastPlace(host) : firstPlace(host);
      } else to = pointFrom(host, n, o, step, 'paragraphboundary');
    } else if (unit === 'lineboundary') {
      const r = caretRect(bn, bo, picked.up);
      const edge = r && placeAtPoint(step > 0 ? 1e7 : -1e7, (r.top + r.bottom) / 2, host);
      if (edge) { to = [edge.node, edge.offset]; up = edge.up; }
      else to = pointFrom(host, bn, bo, step, 'paragraphboundary');
    } else if (unit === 'documentboundary') to = step > 0 ? lastPlace(host) : firstPlace(host);
    else if (unit === 'paragraph') {
      const p = paragraphOf(host, fn, fo);
      const next = placeBeyond(p, step);
      to = next || pointAt(p, step > 0 ? p.text.length : 0);
    } else if (unit === 'paragraphboundary') to = pointFrom(host, bn, bo, step, unit);
    else to = pointFrom(host, fn, fo, step, unit === 'sentence' || unit === 'sentenceboundary' ? 'paragraphboundary' : unit);
    if (!to) return false;
    if (extend) pick(an, ao, ...to);
    else pick(...to);
    [picked.goal, picked.up] = [goal, up];
    return true;
  }
  function selectParagraph(host, node, offset) {
    const p = paragraphOf(host, node, offset);
    return [pointAt(p, 0), pointAt(p, p.text.length)];
  }

  // The text selected as it is shown, a new line between blocks (Blink's plain text of a range).
  function selectedText() {
    const s = pickedState();
    if (!s || collapsedState(s)) return '';
    let top = s.sn;
    while (!inclusiveAncestor(top, s.en)) top = N.parent(top);
    if (N.kind(top) === 3) top = N.parent(top) || top;
    let out = '', lines = 0;
    const say = (text) => {
      if (text === '') return;
      if (lines) { if (out) out += '\n'.repeat(lines); lines = 0; }
      out += text;
    };
    const walk = (n, style) => {
      for (let c = N.first(n); c; c = N.next(c)) {
        const kind = N.kind(c);
        if (kind === 3) {
          if (comparePoints(c, nodeLength(c), s.sn, s.so) < 0 || comparePoints(c, 0, s.en, s.eo) > 0) continue;
          let text = N.string(c, 3);
          text = text.slice(c === s.sn ? s.so : 0, c === s.en ? s.eo : text.length);
          if (style.space) {
            text = text.replace(style.lines ? /[ \t\r\f]+/g : /[ \t\n\r\f]+/g, ' ');
            if (text[0] === ' ' && (lines || out === '' || /[\s]$/.test(out))) text = text.slice(1);
          }
          say(text.replaceAll('\u00A0', ' ').replaceAll('\uFEFF', ''));
        } else if (kind === 1 && picked.range.intersectsNode(wrap(c))) {
          const local = localNameOf(c);
          if (local === 'br') { if (contained(picked.range, c)) { if (lines) say('\n'); else out += '\n'; } continue; }
          if (local === 'script' || local === 'style') continue;
          const own = editStyle(c);
          if (own.none) continue;
          const edge = own.block ? /^(p|h[1-6])$/.test(local) ? 2 : 1 : 0;
          if (edge) { out = out.replace(/ $/, ''); lines = Math.max(lines, edge); }
          walk(c, own);
          if (edge) { out = out.replace(/ $/, ''); lines = Math.max(lines, edge); }
        }
      }
    };
    walk(top, N.kind(top) === 1 ? editStyle(top) : { space: true, lines: false });
    return out;
  }

  // ---- The changes, each kept to be undone. ----

  // What undoes the user's edits: { ops, before, after } each. Dropped once a script changed what they were made on.
  const undoing = { done: [], undone: [], open: null, typing: false };
  const noted = (op) => { if (undoing.open) undoing.open.ops.push(op); };
  function changeData(id, offset, count, data) {
    const old = N.string(id, 3).slice(offset, offset + count);
    replaceData(id, offset, count, data);
    noted({ id, offset, old, data });
  }
  function putNode(id, parent, before) {
    if (N.parent(id)) takeNode(id);
    // (A custom element's callback may have moved what it goes beside, or into it.)
    if (before && N.parent(before) !== parent) before = 0;
    if (!parent || inclusiveAncestor(id, parent)) return;
    insertNode(id, parent, before, false);
    noted({ put: id, parent, before });
  }
  function takeNode(id) {
    const parent = N.parent(id), before = N.next(id);
    wrap(id); // (held, with what it holds, for as long as it can come back)
    removeNode(id, false);
    noted({ took: id, held: wrap(id), parent, before });
  }
  const inTree = (id) => isConnected(id);
  function playOps(ops, back) {
    for (const op of back ? [...ops].reverse() : ops) {
      if (op.id) {
        const [from, to] = back ? [op.data, op.old] : [op.old, op.data];
        if (!inTree(op.id) || N.string(op.id, 3).slice(op.offset, op.offset + from.length) !== from) return false;
        replaceData(op.id, op.offset, from.length, to);
      } else if (back === !!op.took) {
        const id = op.took || op.put;
        if (N.parent(id) || !inTree(op.parent) || (op.before && N.parent(op.before) !== op.parent)) return false;
        insertNode(id, op.parent, op.before, false);
      } else {
        const id = op.took || op.put;
        if (N.parent(id) !== op.parent) return false;
        removeNode(id, false);
      }
    }
    return true;
  }
  function undoEdit(back) {
    const from = back ? undoing.done : undoing.undone, to = back ? undoing.undone : undoing.done;
    const kind = back ? 'historyUndo' : 'historyRedo';
    const host = caretHost();
    if (!askInput(host, kind, null, [])) return true;
    const edit = from.pop();
    if (!edit) return true;
    if (!playOps(edit.ops, back)) { undoing.done = []; undoing.undone = []; }
    else {
      to.push(edit);
      const at = back ? edit.before : edit.after;
      if (at.every((v, k) => k % 2 || (inTree(v) && nodeLength(v) >= at[k + 1]))) pick(...at);
    }
    tellInput(host, kind, null);
    return true;
  }

  // ---- The edits. ----

  const targetRanges = new WeakMap(); // a beforeinput event -> its StaticRanges
  let commanded = false; // the edit is a script's execCommand: it is not asked
  const staticRange = ([sn, so], [en, eo]) => new StaticRange({ startContainer: wrap(sn), startOffset: so, endContainer: wrap(en), endOffset: eo });
  // An input of a composition; what is being composed cannot be refused, what is final can (0898-composition.js).
  const composes = (inputKind) => inputKind.includes('Composition');
  const refusable = (inputKind) => !inputKind.endsWith('CompositionText');
  function askInput(host, inputKind, data, ranges, dataTransfer = null) {
    if (commanded) return true;
    const ev = new G.InputEvent('beforeinput', { bubbles: true, cancelable: refusable(inputKind), composed: true, inputType: inputKind, data, dataTransfer, isComposing: composes(inputKind) });
    targetRanges.set(ev, ranges);
    return fireEvent(wrap(host), ev);
  }
  function tellInput(host, inputKind, data, dataTransfer = null) {
    const isComposing = composes(inputKind);
    if (isComposing && data === '') data = null;
    if (isConnected(host)) fireEvent(wrap(host), new G.InputEvent('input', { bubbles: true, composed: true, inputType: inputKind, data, dataTransfer, isComposing }));
  }
  // An edit of what is selected, of what `reach` gives when it is a caret ([[node, offset], [node, offset]]), or of `over`
  // (such a span): asked, done by `change(host, start, end)`, which says where the caret goes (or what is selected), told.
  // True: the key was the editor's.
  function edit(inputKind, { data = null, dataTransfer = null, text = null, reach = null, over = null, change }) {
    let host = caretHost();
    if (!host) return false;
    let s = pickedState();
    const span = over || (!collapsedState(s) || !reach ? [[s.sn, s.so], [s.en, s.eo]] : reach(host, s.sn, s.so) || [[s.sn, s.so], [s.sn, s.so]]);
    if (!askInput(host, inputKind, data, [staticRange(...span)], dataTransfer)) return true;
    // (Blink's legacy textInput, which React makes its onBeforeInput of.)
    if (text !== null && !fireEvent(wrap(focused || host), textEvent(text))) return true;
    // What the handlers moved or took out: the selection as it is now.
    const held = ([n]) => isConnected(n) && editingHost(n) === host;
    const same = held(span[0]) && held(span[1]) && span.every(([n, o]) => o <= nodeLength(n));
    host = caretHost();
    s = host && pickedState();
    if (!s) return true;
    const types = inputKind === 'insertText' || composes(inputKind);
    const typed = undoing.typing && types && undoing.done.length > 0;
    const before = [s.sn, s.so, s.en, s.eo];
    const [start, end] = same && (over || (reach && collapsedState(s))) ? span : [[s.sn, s.so], [s.en, s.eo]];
    const step = { ops: [], before, after: before };
    undoing.open = step;
    let to;
    try { to = change(host, start, end); } finally { undoing.open = null; }
    if (to && isConnected(to[0])) {
      if (to.length > 2) pick(...to);
      else pick(to[0], Math.min(to[1], nodeLength(to[0])));
    }
    if (step.ops.length) {
      const now = pickedState();
      if (now) step.after = [now.sn, now.so, now.en, now.eo];
      const last = undoing.done[undoing.done.length - 1];
      if (typed) { last.ops.push(...step.ops); last.after = step.after; }
      else undoing.done.push(step);
      if (undoing.done.length > 200) undoing.done.shift();
      undoing.undone = [];
    }
    undoing.typing = types;
    showCaret();
    tellInput(host, inputKind, data, dataTransfer);
    return true;
  }
  function textEvent(text) {
    const ev = new G.TextEvent('textInput', { bubbles: true, cancelable: true, composed: true, view: G });
    ev.initTextEvent('textInput', true, true, G, text);
    return ev;
  }
  // The caret brought into view in the boxes that scroll around it, once the user edited there (a script's execCommand scrolls
  // nothing, in Chromium).
  function showCaret() {
    const s = commanded ? null : pickedState();
    if (!s) return;
    const [, , fn, fo] = pickedEnds(s);
    const r = caretRect(fn, fo, picked.up);
    const e = r && (N.kind(fn) === 1 ? fn : flatParent(fn));
    if (e) bringIntoView(e, e, caretArea(r), 'nearest', 'nearest');
  }
  // (As wide as a pixel of the screen.)
  const caretArea = ({ x, y, height }) => new DOMRect(x, y, 1 / (finite(G.devicePixelRatio) || 1), height);
  // Where the caret is in an editing host that takes the focus: where it was, or its first place.
  function caretInHost(host) {
    const s = pickedState();
    return caretRect(...(s && editingHost(s.sn) === host ? pickedEnds(s).slice(2) : firstPlace(host)));
  }

  const newElement = (host, local) => N.createElement(N.owner(host), HTML_NS, local);
  const isEmptyBlock = (host, block) => {
    for (let n = N.first(block); n; n = nodeAfter(block, n, false)) {
      if (N.kind(n) === 3 && N.string(n, 3) !== '' && (!editStyle(N.parent(n)).space || /[^ \t\n\r\f]/.test(N.string(n, 3)))) return false;
      if (N.kind(n) === 1 && (isHtml(n, 'br') || isAtom(n))) return false;
    }
    return true;
  };
  // A `<br>` for the line of a block left with nothing: the caret before it.
  function holdOpen(host, block) {
    for (let c = N.first(block), next; c; c = next) { next = N.next(c); if (N.kind(c) === 3 || (N.kind(c) === 1 && !editStyle(c).block)) takeNode(c); }
    const br = newElement(host, 'br');
    putNode(br, block, N.first(block));
    return [block, 0];
  }
  // What an edit left empty is taken out, up to its block; the caret's place among what stays.
  function pruneFrom(host, block, id, place) {
    while (id && id !== block && id !== host && isConnected(id)) {
      const kind = N.kind(id);
      if (kind === 3 ? N.string(id, 3) !== '' : N.first(id) || isAtom(id) || editStyle(id).block) break;
      const parent = N.parent(id);
      if (place[0] === id) place = [parent, indexOf(id)];
      else if (place[0] === parent && place[1] > indexOf(id)) place = [parent, place[1] - 1];
      takeNode(id);
      id = parent;
    }
    return place;
  }
  // The boundary point in the text beside it, when there is one in the same line: where text typed goes.
  function intoText(place) {
    const [node, offset] = place;
    if (N.kind(node) !== 1) return place;
    const before = offset > 0 ? N.childAt(node, offset - 1) : 0, after = N.childAt(node, offset);
    let n = before;
    while (n && N.kind(n) === 1 && !isAtom(n) && !isHtml(n, 'br') && !editStyle(n).block) n = N.last(n);
    if (n && N.kind(n) === 3) return [n, nodeLength(n)];
    n = after;
    while (n && N.kind(n) === 1 && !isAtom(n) && !isHtml(n, 'br') && !editStyle(n).block) n = N.first(n);
    return n && N.kind(n) === 3 ? [n, 0] : place;
  }
  // A boundary point beside a block, in it, as Blink's visible positions are: at the start of the one after it, or (`end`,
  // where there is none) at the end of the one before; after a text it is that text's.
  function intoBlock([node, offset], end) {
    if (N.kind(node) !== 1) {
      if (pastBlank(node, 1) === node) return [node, offset];
      // (In the source's white space: between blocks it is beside them.)
      const place = [N.parent(node), indexOf(node)], to = intoBlock(place, end);
      return to[0] === place[0] ? [node, offset] : to;
    }
    const entered = (c) => c && N.kind(c) === 1 && !isAtom(c) && !isHtml(c, 'br') && !isHtml(c, 'table');
    const before = offset > 0 ? pastBlank(N.childAt(node, offset - 1), -1) : 0;
    if (before && !(N.kind(before) === 1 && editStyle(before).block)) return [node, offset];
    let place = [node, offset];
    for (let c = pastBlank(N.childAt(node, offset), 1); entered(c); c = pastBlank(N.first(c), 1)) if (editStyle(c).block) place = [c, 0];
    if (end && place[0] === node) for (let c = before; entered(c); c = pastBlank(N.last(c), -1)) if (editStyle(c).block) place = [c, N.childCount(c)];
    return place;
  }
  // The node itself or the one past the comments and the source's white space between blocks.
  function pastBlank(n, step) {
    while (n && N.kind(n) !== 1 && !(N.kind(n) === 3 && (!editStyle(N.parent(n)).space || /[^ \t\n\r\f]/.test(N.string(n, 3))))) n = step > 0 ? N.next(n) : N.prev(n);
    return n;
  }
  // The caret beside a block, where a line of its own is not begun: in it.
  const caretIn = ([node, offset]) => {
    const c = pastBlank(N.kind(node) === 1 ? N.childAt(node, offset) : node, 1);
    return c && !(N.kind(c) === 1 && editStyle(c).block) ? [node, offset] : intoBlock([node, offset], true);
  };
  // The end of the text before a place that starts one in the same line: what is typed there has its look, as in Blink.
  function leftmost(host, [id, offset]) {
    if (N.kind(id) !== 3 || offset !== 0) return [id, offset];
    const { runs } = paragraphOf(host, id, 0);
    const before = runs[runs.findIndex((r) => r.id === id) - 1];
    return before && !before.atom ? [before.id, nodeLength(before.id)] : [id, offset];
  }
  // A place moved over the white space beside it that is not shown.
  function overHidden(host, [id, offset], step) {
    const run = N.kind(id) === 3 && editStyle(N.parent(id)).space && paragraphOf(host, id, offset).runs.find((r) => r.id === id);
    if (!run || !run.map) return [id, offset];
    const shown = new Set(run.map);
    if (step < 0) while (offset > 0 && !shown.has(offset - 1)) offset--;
    else while (offset < run.text.length && !shown.has(offset)) offset++;
    return [id, offset];
  }
  // Whether nothing makes the line of a place left empty: a `<br>` is to hold it.
  function lineGone(host, [node, offset]) {
    const { text, at, to } = paragraphOf(host, node, offset), br = to && to.br;
    if (text === '' || (at === text.length && text.endsWith('\n'))) return !br;
    return !!br && N.kind(node) === 1 && offset > 0 && N.childAt(node, offset - 1) === br;
  }
  // The content between two boundary points taken out, the blocks they are in joined; where the caret is then.
  function deleteBetween(host, start, end) {
    let [sn, so] = start, [en, eo] = end;
    if (sn === en && so === eo) return caretIn(start);
    [start, end] = [overHidden(host, start, -1), overHidden(host, end, 1)];
    // (The block it begins in is emptied, not taken: all of a page's text deleted leaves its first paragraph.)
    [sn, so] = intoBlock(start, false);
    [en, eo] = caretIn(end);
    if (comparePoints(sn, so, en, eo) >= 0) [[sn, so], [en, eo]] = [start, end];
    const startBlock = blockOf(host, sn), endBlock = blockOf(host, en);
    // (Where it begins on no line, beside a rule or a table alone, what follows is joined to nothing.)
    const line = paragraphOf(host, sn, so), joined = line.text !== '' || !line.to || !line.to.block;
    const range = new Range();
    Object.assign(rangeState.get(range), { sn, so, en, eo });
    fileRange(range);
    let place = [sn, so];
    if (sn === en && N.kind(sn) === 3) changeData(sn, so, eo - so, '');
    else {
      let top = sn;
      while (!inclusiveAncestor(top, en)) top = N.parent(top);
      const out = [];
      const walk = (n) => { for (let c = N.first(n); c; c = N.next(c)) { if (contained(range, c)) out.push(c); else walk(c); } };
      walk(top);
      if (N.kind(sn) === 3) changeData(sn, so, nodeLength(sn) - so, '');
      for (const n of out) if (N.parent(n)) takeNode(n);
      if (N.kind(en) === 3) changeData(en, 0, eo, '');
      const s = rangeState.get(range);
      if (N.kind(sn) !== 3) place = [s.sn, s.so];
    }
    if (joined && startBlock !== endBlock && isConnected(startBlock) && isConnected(endBlock)) {
      // The rest of the last block's line, after the first one's.
      const childOf = (block, n) => { while (n && N.parent(n) !== block) n = N.parent(n); return n; };
      let n = en === endBlock ? N.childAt(endBlock, rangeState.get(range).eo) : childOf(endBlock, en);
      if (N.contains(endBlock, startBlock)) n = N.next(childOf(endBlock, startBlock));
      const before = N.contains(startBlock, endBlock) ? childOf(startBlock, endBlock) : 0;
      // (The first block held open by a `<br>` alone, or ended by one: not between what is joined.)
      const br = before ? N.prev(before) : N.last(startBlock);
      if (br && isHtml(br, 'br') && n) {
        if (place[0] === startBlock && place[1] > indexOf(br)) place = [startBlock, indexOf(br)];
        takeNode(br);
      }
      // (An empty line joined: the `<br>` that held it goes.)
      if (n && isHtml(n, 'br')) { takeNode(n); n = 0; }
      while (n && !(N.kind(n) === 1 && !isHtml(n, 'br') && editStyle(n).block)) {
        const next = N.next(n);
        const ends = isHtml(n, 'br');
        putNode(n, startBlock, before);
        n = ends ? 0 : next;
      }
      for (let b = endBlock; b !== host && b !== startBlock && !N.contains(b, startBlock) && isEmptyBlock(host, b);) { const p = N.parent(b); takeNode(b); b = p; }
    }
    let block = isConnected(startBlock) ? startBlock : blockOf(host, place[0]);
    if (isConnected(en) && en !== sn) place = pruneFrom(host, block, en, place);
    // (Beside what stays, in its text: before the emptied one goes.)
    if (N.kind(sn) === 3 && isConnected(sn) && N.string(sn, 3) === '') place = pruneFrom(host, block, sn, place);
    if (N.kind(sn) !== 3) block = blockOf(host, (place = caretIn(place))[0]);
    if (isEmptyBlock(host, block) && !atLineOf(host, place)) return unwrapBlock(host, holdOpen(host, block));
    // (Only white space that is not shown is left of its text.)
    if (N.kind(place[0]) === 3 && editStyle(N.parent(place[0])).space && !/[^ \t\n\r\f]/.test(N.string(place[0], 3)) && place[1] === 0 && overHidden(host, place, 1)[1] === nodeLength(place[0])) {
      const [id] = place;
      changeData(id, 0, nodeLength(id), '');
      place = pruneFrom(host, block, id, [id, 0]);
    }
    if (lineGone(host, place)) {
      const [id, offset] = place;
      if (N.kind(id) === 3) putNode(newElement(host, 'br'), N.parent(id), offset ? N.next(id) : id);
      else putNode(newElement(host, 'br'), id, N.childAt(id, offset));
      return place;
    }
    place = mendSpaces(host, intoText(place));
    // (Beside another node's text the caret is that one's too, for Blink, and nothing is evened out there; nor is it where
    // the deletion reached another text of the line: that one is, from its start.)
    if (sn !== en && startBlock === endBlock) {
      if (N.kind(en) === 3 && isConnected(en)) { keepSpaces(host, [en, 0]); return place; }
      if (N.kind(sn) === 3) return place;
    }
    if (place[0] !== sn && place[0] !== en) return place;
    const [id, offset] = place = dropHidden(host, place), after = N.kind(id) === 3 && offset === nodeLength(id) ? N.next(id) : 0;
    return N.kind(id) === 3 && (offset < nodeLength(id) || (after && N.kind(after) === 3) || atLineEnd(host, place)) ? keepSpaces(host, place) : place;
  }
  // A `<div>` that says nothing around all there is goes, what it held stays (Blink's RemoveRedundantBlocks).
  function unwrapBlock(host, place) {
    for (let n = place[0]; n && n !== host;) {
      const parent = N.parent(n);
      if (isHtml(n, 'div') && !wrap(n).hasAttributes() && N.first(parent) === n && !N.next(n)) {
        while (N.first(n)) putNode(N.first(n), parent, n);
        takeNode(n);
        if (place[0] === n) place = [parent, place[1]];
      }
      n = parent;
    }
    return place;
  }
  // The white space around a place without what is not shown of it, but beside a no-break space at an end of its text.
  function dropHidden(host, place) {
    const [id, offset] = place;
    if (N.kind(id) !== 3 || !editStyle(N.parent(id)).space) return place;
    const found = paragraphOf(host, id, offset).runs.find((r) => r.id === id);
    if (!found || !found.map || !found.text) return place;
    const shown = new Set(found.map), data = found.text, white = /[ \u00A0\t\n\r\f]/;
    let from = offset, to = offset, kept = '', at = 0;
    while (from > 0 && white.test(data[from - 1])) from--;
    while (to < data.length && white.test(data[to])) to++;
    for (let i = from; i < to; i++) {
      if (!shown.has(i) && !(i === 0 && data[1] === '\u00A0') && !(i + 1 === data.length && data[i - 1] === '\u00A0')) continue;
      kept += data[i];
      if (i < offset) at++;
    }
    if (kept.length < to - from) changeData(id, from, to - from, kept);
    return [id, from + at];
  }
  // What a deletion leaves at its place: a space no more shown there (another follows, its line starts or ends there)
  // becomes a no-break one, the one before first (Blink's DeleteSelectionCommand::FixupWhitespace).
  function mendSpaces(host, place) {
    const [id, offset] = place;
    if (N.kind(id) !== 3 || !editStyle(N.parent(id)).space) return place;
    const data = N.string(id, 3), spaced = (i) => i >= 0 && i < data.length && COLLAPSED.test(data[i]);
    if (!spaced(offset - 1) && !spaced(offset)) return place;
    const p = paragraphOf(host, id, offset), run = p.runs.find((r) => r.id === id);
    if (spaced(offset - 1)) {
      if (spaced(offset) || (offset === data.length && run && run.end >= p.text.length)) changeData(id, offset - 1, 1, '\u00A0');
    } else if (offset === 0 && run && run.start === 0) changeData(id, 0, 1, '\u00A0');
    return place;
  }
  // Whether a line stands at an empty place all the same (what a page's editor keeps there: an U+FEFF).
  const atLineOf = (host, [node, offset]) => paragraphOf(host, node, offset).text !== '';
  const atLineEnd = (host, [node, offset]) => { const p = paragraphOf(host, node, offset), run = p.runs.find((r) => r.id === node); return !run || run.end >= p.text.length; };
  // White space around the caret kept shown where the style collapses it: a run of it is no-break spaces and spaces in
  // turn, a no-break one first, and last at the end of the line or of its text node; one alone is a space, but at those
  // ends (Blink's RebalanceWhitespace).
  function keepSpaces(host, place) {
    const [id, offset] = place;
    if (N.kind(id) !== 3 || !editStyle(N.parent(id)).space) return place;
    const data = N.string(id, 3), white = /[ \u00A0\t\n\r\f]/;
    let from = offset, to = offset;
    while (from > 0 && white.test(data[from - 1])) from--;
    while (to < data.length && white.test(data[to])) to++;
    if (from === to) return place;
    const next = to === data.length ? N.next(id) : 0, joined = next && N.kind(next) === 3 && /^[^ \u00A0\t\n\r\f]/.test(N.string(next, 3));
    const first = from === 0, last = to === data.length && !joined;
    let out = '';
    for (let i = from; i < to; i++) out += (to - from === 1 ? first || last : (i - from) % 2 === 0 || (last && i + 1 === to)) ? '\u00A0' : ' ';
    if (out !== data.slice(from, to)) {
      let a = 0, b = out.length;
      while (out[a] === data[from + a]) a++;
      while (b > a && out[b - 1] === data[from + b - 1]) b--;
      changeData(id, from + a, b - a, out.slice(a, b));
    }
    return [id, offset];
  }
  // Text put at a place (deleted up to there before): in the text beside it, else in a text of its own.
  function putText(host, place, text) {
    if (text === '') return place;
    const p = paragraphOf(host, ...place), rest = p.text.slice(p.at);
    // (What holds an empty line open, a `<br>` or in preserved white space a line feed, goes once it has text.)
    const empty = text !== '\n' && (p.at === 0 || p.text[p.at - 1] === '\n') && (rest === '' || (rest === '\n' && !(p.to && p.to.br)));
    // (White space beside it that is not shown would show with it: it goes first, as in Blink.)
    place = leftmost(host, intoText(place));
    const [id, offset] = overHidden(host, place, -1), [, end] = overHidden(host, place, 1);
    if (N.kind(id) === 3) {
      if (end > offset) changeData(id, offset, end - offset, '');
      changeData(id, offset, 0, text);
      if (empty && rest === '\n' && N.string(id, 3)[offset + text.length] === '\n') changeData(id, offset + text.length, 1, '');
      else if (empty) dropPlaceholder(host, id);
      // (The space it was typed after ends its line no more.)
      if (/[^ ]/.test(text)) keepSpaces(host, [id, offset]);
      return keepSpaces(host, [id, offset + text.length]);
    }
    const t = N.createText(N.owner(host), 3, text);
    putNode(t, id, N.childAt(id, offset));
    if (empty) dropPlaceholder(host, t);
    return keepSpaces(host, [t, text.length]);
  }
  // The `<br>` that held a line open goes once the line has text (a last `<br>` after a text makes no line).
  function dropPlaceholder(host, id) {
    const block = blockOf(host, id);
    let n = nodeAfter(block, id, true);
    while (n && N.kind(n) === 1 && !isHtml(n, 'br') && !isAtom(n) && N.first(n)) n = N.first(n);
    if (!n || !isHtml(n, 'br')) return;
    const after = nodeAfter(block, n, true);
    if (!after || (N.kind(after) === 1 && editStyle(after).block)) takeNode(n);
  }
  function breakLine(host, place) {
    const [id] = intoText(place);
    const style = editStyle(N.kind(id) === 1 ? id : N.parent(id));
    const p = paragraphOf(host, ...place);
    if (style.lines || editMode(host) === 'plain') {
      // (A line feed that ends the block makes no line: two of them.)
      const last = p.at === p.text.length && !p.to;
      const to = putText(host, place, last ? '\n\n' : '\n');
      return last && N.kind(to[0]) === 3 ? [to[0], to[1] - 1] : to;
    }
    let [node, offset] = place;
    if (N.kind(node) === 3) {
      if (offset === 0) [node, offset] = [N.parent(node), indexOf(node)];
      else {
        if (offset < nodeLength(node)) splitText(node, offset);
        [node, offset] = [N.parent(node), indexOf(node) + 1];
      }
    }
    const br = newElement(host, 'br');
    putNode(br, node, N.childAt(node, offset));
    if (p.at === p.text.length && !(p.to && p.to.br)) putNode(newElement(host, 'br'), node, N.next(br));
    return [node, indexOf(br) + 1];
  }
  // A text cut in two; the second one.
  function splitText(id, offset) {
    const rest = N.createText(N.owner(id), 3, N.string(id, 3).slice(offset));
    changeData(id, offset, nodeLength(id) - offset, '');
    putNode(rest, N.parent(id), N.next(id));
    return rest;
  }
  // The block cut in two at the caret (a line of the host itself: its rest put in a `<div>`).
  function breakParagraph(host, place) {
    if (editMode(place[0]) === 'plain') return breakLine(host, place);
    const block = blockOf(host, place[0]);
    const p = paragraphOf(host, ...place);
    const atStart = p.at === 0, atEnd = p.at === p.text.length;
    if (block !== host && isHtml(block, 'li') && p.text === '' && !N.next(block) && N.parent(block) !== host) {
      // Enter in an empty last item ends the list.
      const list = N.parent(block), line = newElement(host, isHtml(N.parent(list), 'li') ? 'li' : 'div');
      const after = isHtml(N.parent(list), 'li') ? N.parent(list) : list;
      putNode(line, N.parent(after), N.next(after));
      takeNode(block);
      if (!N.first(list)) takeNode(list);
      return holdOpen(host, line);
    }
    const heading = /^h[1-6]$/.test(localNameOf(block));
    const made = block === host || (heading && atEnd) ? newElement(host, 'div') : cloneId(block, false, N.owner(block));
    if (block === host && p.text === '') {
      // An empty line of the host's own stays, its `<br>` holding it; where there is nothing at all, two blocks.
      let first = p.to && p.to.br ? childHolding(host, p.to.br, 0) : 0;
      if (!first) { first = newElement(host, 'div'); putNode(first, host, childHolding(host, ...place)); holdOpen(host, first); }
      putNode(made, host, N.next(first));
      return holdOpen(host, made);
    }
    if (atStart && !atEnd) {
      // An empty line before: the block itself keeps the caret.
      const child = block === host ? childHolding(host, ...place) : block;
      putNode(made, N.parent(child) || host, child);
      holdOpen(host, made);
      return place;
    }
    if (block === host) {
      let n = splitAt(host, host, place);
      const before = n ? N.prev(n) : N.last(host);
      while (n && !(N.kind(n) === 1 && !isHtml(n, 'br') && editStyle(n).block)) { const next = N.next(n), ends = isHtml(n, 'br'); putNode(n, made, 0); n = ends ? 0 : next; }
      putNode(made, host, before ? N.next(before) : N.first(host));
    } else {
      let n = splitAt(host, block, place);
      while (n) { const next = N.next(n); putNode(n, made, 0); n = next; }
      putNode(made, N.parent(block), N.next(block));
      if (isEmptyBlock(host, block)) holdOpen(host, block);
    }
    // (A line feed that ends the first one now makes no line of its own.)
    if (p.text[p.at - 1] === '\n') putNode(newElement(host, 'br'), block, block === host ? made : 0);
    if (atEnd || isEmptyBlock(host, made)) return holdOpen(host, made);
    return intoText(placeFrom(host, N.first(made), 1) || [made, 0]);
  }
  const childHolding = (top, node, offset) => {
    if (node === top) return N.childAt(top, offset);
    while (N.parent(node) !== top) node = N.parent(node);
    return node;
  };
  // The inline elements of `top` around a place cut in two there; the child of `top` that starts what follows (0: none).
  function splitAt(host, top, [node, offset]) {
    let after;
    if (N.kind(node) === 3) {
      after = offset === 0 ? node : offset >= nodeLength(node) ? N.next(node) : splitText(node, offset);
      node = N.parent(node);
    } else after = N.childAt(node, offset);
    while (node !== top) {
      const parent = N.parent(node);
      if (!after) after = N.next(node);
      else if (after === N.first(node)) after = node;
      else {
        const rest = cloneId(node, false, N.owner(node));
        removeA(rest, 'id');
        putNode(rest, parent, N.next(node));
        for (let n = after; n;) { const next = N.next(n); putNode(n, rest, 0); n = next; }
        after = rest;
      }
      node = parent;
    }
    return after;
  }

  // Text typed over what is between two boundary points: it has the look of the first character it takes the place of, in
  // whose text it goes (Blink's typing style).
  function typeOver(host, a, b, text) {
    let [n, offset] = intoBlock(a, false);
    const block = blockOf(host, n);
    if (N.kind(n) !== 3) { const c = N.childAt(n, offset); n = c || 0; offset = 0; }
    while (n && !(N.kind(n) === 3 && offset < nodeLength(n) && blockOf(host, n) === block)) { n = N.kind(n) === 1 && isAtom(n) ? 0 : nodeAfter(block, n, false); offset = 0; }
    if (!n || text === '' || comparePoints(n, offset, ...b) >= 0) return putText(host, deleteBetween(host, a, b), text);
    const to = b[0] === n ? [n, b[1] + text.length] : b;
    // (A space at its ends is shown until what it takes the place of is gone.)
    changeData(n, offset, 0, editStyle(N.parent(n)).space ? text.replace(/^ +| +$/g, (s) => '\u00A0'.repeat(s.length)) : text);
    deleteBetween(host, [n, offset + text.length], to);
    if (/[^ ]/.test(text)) keepSpaces(host, [n, offset]);
    return keepSpaces(host, [n, offset + text.length]);
  }
  const typeText = (text, kind = 'insertText') => edit(kind, { data: text, text, change(host, a, b) {
    const wants = formatsWanted();
    const place = a[0] === b[0] && a[1] === b[1] ? putText(host, caretIn(a), text) : typeOver(host, a, b, text);
    return formatTyped(host, wants, place, text.length);
  } });
  const typeLine = () => edit('insertLineBreak', { text: '\n', change: (host, a, b) => breakLine(host, deleteBetween(host, a, b)) });
  function typeParagraph() {
    if (editMode(caretHost()) === 'plain') return typeLine();
    return edit('insertParagraph', { text: '\n', change: (host, a, b) => breakParagraph(host, deleteBetween(host, a, b)) });
  }
  // Lines of plain text, as pasted: a paragraph each.
  function putLines(host, place, text) {
    const lines = text.replace(/\r\n?/g, '\n').split('\n');
    lines.forEach((line, k) => {
      if (k) place = editMode(host) === 'plain' || editStyle(blockOf(host, place[0])).lines ? breakLine(host, place) : breakParagraph(host, place);
      place = putText(host, place, line);
    });
    return place;
  }
  function pasteText(text) {
    const plain = editMode(caretHost()) === 'plain';
    edit('insertFromPaste', { data: plain ? text : null, dataTransfer: plain ? null : clipboardData(text), change: (host, a, b) => putLines(host, deleteBetween(host, a, b), text) });
  }
  const DELETE_KINDS = { character: 'Content', word: 'Word', lineboundary: 'SoftLine', paragraphboundary: 'HardLine' };
  function deleteUnit(step, unit) {
    const kind = 'delete' + (caretHost() && collapsedState(pickedState()) ? DELETE_KINDS[unit] : 'Content') + (step > 0 ? 'Forward' : 'Backward');
    let box = 0;
    return edit(kind, {
      reach(host, node, offset) {
        [node, offset] = caretIn([node, offset]);
        let to = null;
        if (unit === 'lineboundary') {
          const r = caretRect(node, offset, picked.up);
          const edge = r && placeAtPoint(step > 0 ? 1e7 : -1e7, (r.top + r.bottom) / 2, host);
          to = edge ? [edge.node, edge.offset] : pointFrom(host, node, offset, step, 'paragraphboundary');
          // (At the line's edge already: the character before it.)
          if (to && comparePoints(...to, node, offset) === 0) to = pointFrom(host, node, offset, step, 'character');
        } else to = pointFrom(host, node, offset, step, unit);
        if (!to) return null;
        // Past the edge of its paragraph: a rule goes by itself, a table is selected before it goes (forward only), what
        // cannot be edited goes with the edge.
        const line = paragraphOf(host, node, offset), edge = step > 0 ? line.to : line.from;
        if (blockOf(host, to[0]) !== blockOf(host, node) || (edge && edge.block && stopFrom(line.text, line.at, step) < 0)) {
          const [n, o] = to, near = N.kind(n) === 1 ? N.childAt(n, step > 0 ? o : o - 1) : 0;
          if (near && N.kind(near) === 1 && isAtom(near) && editStyle(near).block) {
            if (isHtml(near, 'hr')) box = near;
            to = (!box && placeFrom(host, step > 0 ? nodeAfter(host, near, true) : nodeBefore(host, near), step)) || [n, o + step];
          } else if (step > 0) {
            for (let b = to[0]; b && b !== host; b = N.parent(b)) if (isHtml(b, 'table') && !N.contains(b, node)) box = b;
            if (box) to = [N.parent(box), indexOf(box) + 1];
          }
        }
        // (Backspace takes a letter's accent alone, but an emoji whole.)
        if (unit === 'character' && step < 0 && to[0] === node && offset - to[1] > 1) {
          const cut = N.string(node, 3).slice(to[1], offset), last = String.fromCodePoint(cut.codePointAt(cut.length - 2) > 0xFFFF ? cut.codePointAt(cut.length - 2) : cut.charCodeAt(cut.length - 1));
          if (/^\p{M}$/u.test(last) && !/[\uFE00-\uFE0F]$|\u20E3|\p{Extended_Pictographic}/u.test(cut)) to = [node, offset - last.length];
        }
        return step > 0 ? [[node, offset], to] : [to, [node, offset]];
      },
      change(host, a, b) {
        if (a[0] === b[0] && a[1] === b[1]) return null;
        if (!box || !isConnected(box)) return deleteBetween(host, step > 0 ? leftmost(host, a) : a, b);
        if (isHtml(box, 'table')) { pick(...a, ...b); return null; }
        const [n, o] = step > 0 ? a : b, moved = n === N.parent(box) && o > indexOf(box);
        takeNode(box);
        return [n, moved ? o - 1 : o];
      },
    });
  }
  const cutText = () => edit('deleteByCut', { change: (host, a, b) => deleteBetween(host, a, b) });
  function selectAllOf(host) { pick(host, 0, host, N.childCount(host)); return true; }

  // ---- The user's keys, text and presses in an editing host. ----

  // A key's default action there: true when it was the editor's (the host then does nothing with it).
  function editingKey(host, i) {
    const key = String(i.key), lower = key.toLowerCase();
    const { shiftKey: shift, ctrlKey: ctrl, altKey: alt, metaKey: meta } = i;
    const command = lilyMacintosh ? meta : ctrl;
    // (macOS: Option for a word, Command for the line and the text; elsewhere Control for both.)
    const word = lilyMacintosh ? alt : ctrl;
    const go = (step, unit) => { moveSelection(!!shift, step, unit); showCaret(); return true; };
    switch (key) {
      case 'ArrowLeft': case 'ArrowRight': {
        const step = key === 'ArrowRight' ? 1 : -1;
        return go(step, lilyMacintosh && meta ? 'lineboundary' : word ? 'word' : 'character');
      }
      case 'ArrowUp': case 'ArrowDown': {
        const step = key === 'ArrowDown' ? 1 : -1;
        return go(step, lilyMacintosh && meta ? 'documentboundary' : word ? 'paragraphboundary' : 'line');
      }
      case 'Home': case 'End':
        return go(key === 'End' ? 1 : -1, command ? 'documentboundary' : 'lineboundary');
      case 'PageUp': case 'PageDown':
        return false;
      case 'Backspace':
        return deleteUnit(-1, lilyMacintosh && meta ? 'lineboundary' : word ? 'word' : 'character');
      case 'Delete':
        if (shift && !lilyMacintosh) break;
        return deleteUnit(1, lilyMacintosh && meta ? 'lineboundary' : word ? 'word' : 'character');
      case 'Enter':
        return meta ? false : shift ? typeLine() : typeParagraph();
    }
    if (command && !alt) {
      switch (lower) {
        case 'a': return selectAllOf(host);
        case 'c': clipboardAction(focused || host, 'copy', selectedText(), null); return true;
        case 'x': clipboardAction(focused || host, 'cut', selectedText(), cutText); return true;
        case 'v': return pasteAction(focused || host, pasteText);
        case 'z': return undoEdit(!shift);
        case 'y': if (!lilyMacintosh) return undoEdit(false); break;
        case 'b': formatSelection('bold'); return true;
        case 'i': formatSelection('italic'); return true;
        case 'u': formatSelection('underline'); return true;
      }
      return false;
    }
    // macOS' own keys of a text (Control and a letter).
    if (lilyMacintosh && ctrl && !alt && !meta) {
      switch (lower) {
        case 'a': return go(-1, 'paragraphboundary');
        case 'e': return go(1, 'paragraphboundary');
        case 'b': return go(-1, 'character');
        case 'f': return go(1, 'character');
        case 'p': return go(-1, 'line');
        case 'n': return go(1, 'line');
        case 'h': return deleteUnit(-1, 'character');
        case 'd': return deleteUnit(1, 'character');
        case 'k': return deleteUnit(1, 'paragraphboundary');
      }
    }
    return false;
  }
  // document.execCommand's commands in an editing host: undefined for one that is not its.
  function editingCommand(command, value) {
    const host = caretHost();
    if (!host) return undefined;
    const before = commanded;
    commanded = true;
    try {
      switch (command) {
        case 'inserttext': return typeText(String(value ?? ''));
        case 'delete': return deleteUnit(-1, 'character');
        case 'forwarddelete': return deleteUnit(1, 'character');
        case 'insertparagraph': return typeParagraph();
        case 'insertlinebreak': return typeLine();
        case 'selectall': return selectAllOf(host);
        case 'undo': return undoEdit(true);
        case 'redo': return undoEdit(false);
        case 'bold': case 'italic': case 'underline': return formatSelection(command);
        default: return undefined;
      }
    } finally { commanded = before; }
  }

  // A press in an editing host: the caret at the nearest place, a word, a paragraph, then what the drag extends.
  // On what is selected, it moves nothing until the button is let go there: the caret then (`inside`).
  let pressing = null; // { host, unit, from, to, inside }
  function unitAround(host, at, unit) {
    if (unit === 'character') return [at, at];
    if (unit === 'paragraph') return selectParagraph(host, ...at);
    const p = paragraphOf(host, ...at);
    const [from, to] = wordAround(p.text, p.at);
    return [pointAt(p, from), pointAt(p, to)];
  }
  // (`clicks`: the presses so far at this place. True when the press was the editor's.)
  function pressEditing(target, clicks, extend) {
    pressing = null;
    const host = editingHost(target);
    if (!host || isEdited(target) || (focused && isEdited(focused))) return false;
    if (!fireEvent(wrap(target), new Event('selectstart', { bubbles: true, cancelable: true }))) return true;
    const place = placeAtPoint(input.x, input.y, host);
    const at = place ? [place.node, place.offset] : lastPlace(host);
    const unit = clicks % 3 === 1 ? 'character' : clicks % 3 === 2 ? 'word' : 'paragraph';
    const s = pickedState();
    if (extend && s && editingHost(s.sn) === host) {
      const [an, ao] = picked.loose && !startMoves(at, s) ? [s.sn, s.so] : picked.loose ? [s.en, s.eo] : pickedEnds(s);
      pick(an, ao, ...at);
      picked.loose = lilyMacintosh;
      pressing = { host, unit: 'character', from: [an, ao], to: [an, ao] };
      return true;
    }
    if (unit === 'character' && s && !collapsedState(s) && comparePoints(...at, s.sn, s.so) >= 0 && comparePoints(...at, s.en, s.eo) <= 0) {
      pressing = { host, unit, from: at, to: at, inside: true };
      return true;
    }
    const [from, to] = unitAround(host, at, unit);
    pick(...from, ...to);
    if (unit === 'character' && place) picked.up = place.up;
    picked.loose = lilyMacintosh;
    pressing = { host, unit, from, to };
    return true;
  }
  // Whether what extends a selection without a direction to a place moves its start: before it, or nearer to it.
  function startMoves(at, s) {
    if (comparePoints(...at, s.sn, s.so) <= 0) return true;
    if (comparePoints(...at, s.en, s.eo) >= 0) return false;
    const letters = (an, ao, fn, fo) => {
      const r = new Range();
      Object.assign(rangeState.get(r), { sn: an, so: ao, en: fn, eo: fo });
      return String(r).length;
    };
    return letters(s.sn, s.so, ...at) <= letters(...at, s.en, s.eo);
  }
  const dragged = () => Math.abs(input.x - input.downX) > 3 || Math.abs(input.y - input.downY) > 3;
  function releaseEditing({ host, from, inside }) {
    if (inside && isConnected(host) && isConnected(from[0])) pick(...from);
  }
  function dragEditing() {
    if (!pressing || (pressing.inside && !dragged())) return;
    pressing.inside = false;
    const { host, unit, from, to } = pressing;
    if (!isConnected(host) || !isConnected(from[0]) || !isConnected(to[0])) { pressing = null; return; }
    const place = placeAtPoint(input.x, input.y, host);
    if (!place) return;
    const [a, b] = unitAround(host, [place.node, place.offset], unit);
    if (comparePoints(...a, ...from) < 0) pick(...to, ...a);
    else pick(...from, ...(comparePoints(...b, ...to) > 0 ? b : to));
    picked.loose = lilyMacintosh;
    showCaret();
  }

  // A press in a text control does the same with its value (its own selection, not the page's): { id, unit, from, to,
  // inside } until the button is let go. The host says only which character is under the pointer, by its rank: it draws
  // the text, and a password's stays here.
  let fieldPress = null;
  function fieldPlace(id) {
    forceLayout();
    const h = N.hostId(id);
    let rank = numberIsNaN(h) ? null : hostJson('edit.field', JSON.stringify([input.x, input.y, h]));
    if (typeof rank !== 'number') return -1;
    const v = fieldText(id);
    let at = 0;
    for (; rank > 0 && at < v.length; rank--) at += charAfter(v, at);
    return at;
  }
  function fieldUnit(id, at, unit) {
    if (unit === 'character') return [at, at];
    const v = fieldText(id);
    // (A password's words are not shown; what is on one line is taken whole.)
    if (isHtml(id, 'input') && (unit === 'paragraph' || inputType(id) === 'password')) return [0, v.length];
    const start = lineStart(v, at), end = lineEnd(v, at);
    if (unit === 'paragraph') return [start, Math.min(end + 1, v.length)];
    return wordAround(v.slice(start, end), at - start).map((i) => start + i);
  }
  function selectPressed(id, start, end, back) {
    selectInField(id, start, end, lilyMacintosh || start === end ? 'none' : back ? 'backward' : 'forward', 0, back);
  }
  // (`before`: its selection before the press gave it the focus. True when the press was the control's.)
  function pressField(id, clicks, extend, before, had) {
    fieldPress = null;
    if (focused !== id && !isDisabledControl(id)) return false;
    const [s, e, direction] = selectionOf(id);
    // What a script selected as the focus came stays (the address a field selects when it is pressed), in Blink too.
    if (s !== e && (s !== before[0] || e !== before[1])) return true;
    const at = fieldPlace(id);
    if (at < 0) return false;
    // (No `selectstart`: Blink fires it on the control's own text, which no listener of the page hears.)
    if (composition && composition.id === id) settleComposition();
    // (What is typed after it is undone on its own.)
    const edits = fieldEdits.get(wrap(id));
    if (edits) edits.open = false;
    if (extend) {
      const startMoves = direction === 'backward' || (direction === 'none' && s !== e && (at <= s || (at < e && at - s <= e - at)));
      const from = startMoves ? e : s;
      fieldPress = { id, unit: 'character', from, to: from, inside: false };
      selectPressed(id, Math.min(from, at), Math.max(from, at), at < from);
      return true;
    }
    const unit = clicks % 3 === 1 ? 'character' : clicks % 3 === 2 ? 'word' : 'paragraph';
    const [from, to] = fieldUnit(id, at, unit);
    // (In what is selected, it may be dragged: the caret comes at the release; not in a control the press focused.)
    fieldPress = { id, unit, from, to, inside: had && unit === 'character' && s !== e && at >= s && at <= e };
    if (!fieldPress.inside) selectPressed(id, from, to);
    return true;
  }
  // The press that opens the context menu on macOS: in what is selected nothing moves, else the word under it is selected,
  // and beside one the caret goes there. (The second half of a word's last letter is nearest the place after it.)
  function pressMenu(target) {
    const word = (text) => /[\p{L}\p{N}]/u.test(text);
    if (isTextField(target)) {
      const at = focused === target ? fieldPlace(target) : -1;
      const [s, e] = selectionOf(target);
      if (at < 0 || (s !== e && at >= s && at <= e)) return;
      for (const near of [at, at - 1]) {
        const [from, to] = near < 0 ? [0, 0] : fieldUnit(target, near, 'word');
        if (word(fieldText(target).slice(from, to))) return selectPressed(target, from, to);
      }
      return selectPressed(target, at, at);
    }
    const host = editingHost(target), place = host && placeAtPoint(input.x, input.y, host);
    if (!place) return;
    const at = [place.node, place.offset], s = pickedState();
    if (s && !collapsedState(s) && comparePoints(...at, s.sn, s.so) >= 0 && comparePoints(...at, s.en, s.eo) <= 0) return;
    for (const near of [at[1], at[1] - 1]) {
      if (near < 0 || (near < at[1] && N.kind(at[0]) !== 3)) continue;
      const [from, to] = unitAround(host, [at[0], near], 'word');
      pick(...from, ...to);
      if (word(selectedText())) break;
    }
    if (!word(selectedText())) pick(...at, ...at);
    picked.loose = true;
  }
  function dragField() {
    if (!fieldPress || (fieldPress.inside && !dragged())) return;
    const { id, unit, from, to } = fieldPress;
    const at = isConnected(id) ? fieldPlace(id) : -1;
    if (at < 0) { fieldPress = null; return; }
    fieldPress.inside = false;
    const [a, b] = fieldUnit(id, at, unit), back = a < from;
    selectPressed(id, back ? a : from, back ? to : Math.max(b, to), back);
  }
  function releaseField() {
    if (!fieldPress) return;
    const { id, from, inside } = fieldPress;
    fieldPress = null;
    if (!isConnected(id)) return;
    if (inside) selectPressed(id, from, from);
    const [s, e] = selectionOf(id);
    if (s !== e) tellSelection(id, SELECT);
  }

  // An element took the focus: an editing host has the caret, at its start when the selection is elsewhere; what is typed
  // in a field is not in the page's selection.
  function selectionFollowsFocus(id, by) {
    if (focused !== id) return;
    if (isEdited(id)) {
      const p = N.parent(id);
      if (!p || !picked.range || !inPage(id)) return;
      pickedInto = true;
      try { pick(p, indexOf(id)); } finally { pickedInto = false; }
      return;
    }
    if (by === 'press') return;
    const host = editingHost(id), s = host && pickedState();
    if (host !== id || (s && editingHost(s.sn) === host)) return;
    pick(...firstPlace(host));
  }

  // ---- With the host. ----

  // What the host draws of it: where it starts and ends, and the host whose caret blinks.
  function selectionRecord() {
    const s = pickedState();
    if (!s) return '{"o":"dsel"}';
    const [an, ao, fn, fo] = pickedEnds(s);
    const host = caretHost();
    // (An element's own points: its text's, for what a selection covers.)
    const a = hostPlace(an, ao), f = collapsedState(s) ? a : hostPlace(fn, fo);
    if (!a || !f) return '{"o":"dsel"}';
    const h = host ? N.hostId(host) : Number.NaN;
    return JSON.stringify({ o: 'dsel', a, f, e: numberIsNaN(h) ? null : h, u: picked.up });
  }
  function flushSelection() {
    if (!picked.range && !pickedTold.host && pickedTold.sent === '{"o":"dsel"}') return;
    const record = selectionRecord();
    if (record === pickedTold.sent) return;
    pickedTold.sent = record;
    pickedTold.host = false;
    hostRecords.push(record);
  }
  // What the user selected in the page's text, as the host has it: the same, not sent back.
  function selectionFromHost(text) {
    const places = JSON.parse(text);
    const a = places && pointOfPlace(places[0]), f = places && pointOfPlace(places[1]);
    if (a && f && N.root(a[0]) === N.root(f[0])) pick(...a, ...f);
    else pickRange(null);
    pickedTold.sent = selectionRecord();
    pickedTold.host = true;
  }
