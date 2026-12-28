  // ---- What an input method composes: a dead key's accent, a phrase being chosen. Its text is in the page while it lasts,
  // replaced as it changes, each change told as Blink tells it: compositionstart, then compositionupdate, beforeinput (not
  // cancelable) and input for each, compositionend. The host gives it (`__lily_event`'s class 'compose').
  //
  // What is final is told as the page's user agent has it wait for: Chromium's, one last insertCompositionText; WebKit's
  // (no Chrome in it), what was composed taken out (deleteCompositionText), then typed (insertFromComposition, which the
  // page may refuse). Slate and Lexical read there which of the two will bring them the text, and lose it with the other.
  // ----

  // { id: the text control or 0, at: its start in the control's value, range: the text's live range elsewhere, text, was:
  // what the control held before it, wants: the formats asked for at the caret (0899-formatting.js) }.
  let composition = null;
  const composesAsWebKit = () => { const agent = pageUserAgent || defaultUserAgent; return agent.includes('AppleWebKit') && !/Chrom(e|ium)/.test(agent); };
  const tellComposed = (type, data) => fireEvent(wrap(focused || bodyId() || mainDocument), new G.CompositionEvent(type, { bubbles: true, cancelable: true, composed: true, view: G, data }));
  // Where the text being composed is: null once a script took it out.
  function composedSpan() {
    const { id, at, range, text } = composition;
    if (id) return wrap(id).value.slice(at, at + text.length) === text ? [at, at + text.length] : null;
    if (!range) return null;
    const s = rangeState.get(range);
    if (N.kind(s.sn) !== 3 || s.sn !== s.en || !isConnected(s.sn) || N.string(s.sn, 3).slice(s.so, s.eo) !== text) return null;
    return [[s.sn, s.so], [s.en, s.eo]];
  }
  // The composition ends as it is: its element loses the focus, or its text is the page's no more.
  function settleComposition() {
    if (!composition) return;
    const { text } = composition;
    composition = null;
    tellComposed('compositionend', text);
  }
  // `text` in place of what was composed; `last`: it stays. `from`, `count`: what is selected in it.
  function putComposed(text, last, from = text.length, count = 0, kind = 'insertCompositionText') {
    const updates = kind === 'insertCompositionText', types = last && kind !== 'deleteCompositionText';
    if (updates) tellComposed('compositionupdate', text);
    // (WebKit asks with the legacy textInput first.)
    else if (types && !fireEvent(wrap(focused || caretHost() || bodyId()), textEvent(text))) return;
    if (!composition) return; // (a handler took the focus away)
    let span = composedSpan();
    const { id } = composition;
    const data = kind === 'deleteCompositionText' ? null : text;
    if (id) {
      if (!editable(id) || focused !== id) return;
      const el = wrap(id);
      if (!beforeInput(id, kind, data) || !composition) return;
      // (Nothing composed yet: over what is selected.)
      span = (composition.text !== '' && composedSpan()) || selectionOf(id).slice(0, 2);
      const v = el.value, [start, end] = span;
      const { was } = composition;
      // (Only what is final is held to the control's maxlength.)
      const fits = last ? fittingText(id, start, end, text) : text;
      if (types && updates && !fireEvent(el, textEvent(fits))) return;
      el.value = v.slice(0, start) + fits + v.slice(end);
      if (composition) Object.assign(composition, { at: start, text: fits });
      // (Undone at once, as typed.)
      if (last && start === was.at) noteFieldEdit(el, was.value, { kind: 'insertCompositionText', at: start, old: was.old, text: fits, selected: was.selected });
      if (last) selectInField(id, start + fits.length, start + fits.length);
      else selectInField(id, start + from, start + from + count);
      showTyped(id);
      if (!typing || typing.id !== id) typing = { id, from: v };
      fireEvent(el, new G.InputEvent('input', { bubbles: true, composed: true, inputType: kind, data: text === '' ? null : fits, isComposing: true }));
      return;
    }
    edit(kind, {
      data, text: types && updates ? text : null, over: span,
      change(host, a, b) {
        let place;
        // (In its own text, or in that of what it takes the place of: the node an editor holds on to.)
        if (text !== '' && a[0] === b[0] && N.kind(a[0]) === 3 && a[1] < b[1]) {
          changeData(a[0], a[1], b[1] - a[1], text);
          place = keepSpaces(host, [a[0], a[1] + text.length]);
        } else place = putText(host, deleteBetween(host, a, b), text);
        const [node, end] = place;
        if (!composition) return place;
        composition.text = text;
        composition.range = null;
        if (text === '' || N.kind(node) !== 3) return place;
        const r = new Range(), start = end - text.length;
        // (As it is in the page: a space may have been made one that shows.)
        composition.text = N.string(node, 3).slice(start, end);
        Object.assign(rangeState.get(r), { sn: node, so: start, en: node, eo: end });
        fileRange(r);
        composition.range = r;
        return last ? formatTyped(host, composition.wants, place, text.length) : [node, start + from, node, start + from + count];
      },
    });
  }
  // What the host's input method did: 'mark' (`data` is being composed, '' given up), 'commit' (`data` is final), or
  // 'replace' (`data` for the `count` units that start `from` before the caret: an accent chosen for a letter held).
  function composeInput(m) {
    const init = m.init || {};
    const data = String(init.data ?? ''), from = Math.max(0, init.from | 0), count = Math.max(0, init.count | 0);
    if (m.type === 'replace') {
      if (composition && !composedSpan()) composition = null;
      settleComposition();
      const id = editable(focused) ? focused : 0;
      if (id) {
        const end = selectionOf(id)[0], start = Math.max(0, end - from);
        selectInField(id, start, Math.min(end, start + count));
      } else {
        const host = caretHost(), s = host && pickedState();
        if (!s) return '';
        const back = ([n, o], units) => {
          while (units > 0) {
            const near = N.kind(n) === 3 ? Math.min(units, o) : 0;
            const to = near ? [n, o - near] : pointFrom(host, n, o, -1, 'character');
            if (!to || (to[0] === n && to[1] === o)) break;
            [n, o] = to;
            units -= near || 1;
          }
          return [n, o];
        };
        const caret = [s.sn, s.so];
        pick(...back(caret, from), ...(count < from ? back(caret, from - count) : caret));
      }
      return data ? textInput({ init: { data } }) : 'handled';
    }
    // (A word chosen in place of another: `from` is where it starts in a field's value; in an editing host, it is selected.)
    if (m.type === 'correct') {
      settleComposition();
      if (editable(focused)) return editText(focused, from, from + count, data, 'insertReplacementText', data) ? 'handled' : '';
      return typeText(data, 'insertReplacementText') ? 'handled' : '';
    }
    const last = m.type === 'commit' || data === '';
    // (Its text taken out by a script or a key: it is no more, and Blink tells nothing of it.)
    if (composition && composition.text !== '' && !composedSpan()) composition = null;
    if (!composition) {
      if (data === '') return '';
      if (last) return textInput({ init: { data } });
      const id = editable(focused) ? focused : 0;
      if (!id && !caretHost()) return '';
      const el = id && wrap(id);
      const s = id ? null : pickedState();
      const chosen = id ? fieldText(id).slice(...selectionOf(id)) : s && !collapsedState(s) ? selectedText() : '';
      composition = { id, at: id ? selectionOf(id)[0] : 0, range: null, text: '', was: null, wants: id ? {} : formatsWanted() };
      if (id) composition.was = { value: el.value, at: selectionOf(id)[0], old: chosen, selected: selectionOf(id).slice(0, 2) };
      tellComposed('compositionstart', chosen);
      if (!composition) return 'handled';
      if ((editable(focused) ? focused : 0) !== id) { settleComposition(); return 'handled'; }
    }
    if (last && composesAsWebKit()) {
      if (composition.text !== '') putComposed('', data === '', 0, 0, 'deleteCompositionText');
      if (data !== '' && composition) putComposed(data, true, data.length, 0, 'insertFromComposition');
    } else putComposed(data, last, Math.min(from, data.length), Math.min(count, Math.max(0, data.length - from)));
    if (last && composition) { composition = null; tellComposed('compositionend', data); }
    return 'handled';
  }
