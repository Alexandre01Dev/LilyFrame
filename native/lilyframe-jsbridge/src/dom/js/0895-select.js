  // A scripted host has no OS picker. Keep the focus on the select and mirror the
  // pending option in a temporary listbox. The original options are never moved.
  let selectPopup = null;
  let selectSerial = 0;
  /** A colour that lets what is under it through. */
  const CLEAR = /^(?:|transparent|rgba\(.*, 0(?:\.\d+)?\))$/;
  /** Whether an element of this computed style is drawn on dark. */
  const isDark = (style) => {
    const schemes = String(style.colorScheme).split(/\s+/);
    return schemes.includes('dark') && (colorScheme === 'dark' || !schemes.includes('light'));
  };
  const makeElement = (tag) => wrap(createElementFor(mainDocument, HTML_NS, tag, null, true));
  function canPick(id) {
    return isConnected(id) && getA(id, 'hidden') === null && !isDisabledControl(id) && !isMultiple(id)
      && (parseNonNegative(getA(id, 'size') ?? '') || 1) === 1;
  }
  function optionVisible(o) {
    return getA(o, 'hidden') === null && getA(N.parent(o), 'hidden') === null;
  }
  function canChoose(o) {
    return optionVisible(o) && !isDisabledControl(o) && !isDisabledControl(N.parent(o));
  }
  function closeSelectPopup() {
    if (!selectPopup) return;
    const { id, panel, saved } = selectPopup;
    if (!panel) { closePicker(); return; }
    selectPopup = null;
    tellOpen(id, '');
    panel.remove();
    for (const [name, value] of saved) {
      if (value === null) removeA(id, name);
      else setA(id, name, value);
    }
  }
  function commitChoice(id, option) {
    closeSelectPopup();
    // An event handler may have rebuilt the list since the popup opened. Never
    // use an old index as a reference to a different option.
    if (!option || !canPick(id) || selectOf(option) !== id || !canChoose(option) || optionSelected(option)) return;
    setOptionSelected(option, true, false);
    changedByUser(id);
    fireSimple(id, 'input', { bubbles: true, composed: true });
    fireSimple(id, 'change', { bubbles: true });
  }
  function markChoice(p, entry, scroll) {
    if (!entry || !entry.enabled) return;
    if (p.panel && p.current && p.current !== entry) {
      p.current.row.style.backgroundColor = p.current.paper;
      p.current.row.style.color = p.current.ink;
    }
    p.current = entry;
    // (An option its page draws: the focus is on it.)
    if (!p.panel) { focusElement(idOf(entry.source), true); entry.source.scrollIntoView({ block: 'nearest' }); return; }
    entry.row.style.backgroundColor = p.highlight;
    entry.row.style.color = p.highlightText;
    setA(p.id, 'aria-activedescendant', entry.row.id);
    if (!scroll || p.height >= p.content) return;
    const top = p.panel.scrollTop;
    if (entry.y < top) p.panel.scrollTop = entry.y;
    else if (entry.y + p.line + p.edges > top + p.height) p.panel.scrollTop = entry.y + p.line + p.edges - p.height;
  }
  /** How wide the widest of a list's options is written, in CSS pixels, its room on both sides in it. */
  function widest(entries, style) {
    const context = makeElement('canvas').getContext('2d');
    if (!context) return 0;
    context.font = [style.fontStyle, style.fontWeight, style.fontSize, style.fontFamily].join(' ');
    let most = 0;
    for (const { row } of entries) most = Math.max(most, context.measureText(row.textContent).width + (parseFloat(row.style.paddingLeft) || 4) + 4);
    return Math.ceil(most);
  }
  // ---- `appearance: base-select` on a list and its `::picker(select)`: the page draws both, the list's own options in a
  // box the host shows over the page (`picker`: where) while it is open. ----
  const drawsPicker = (field) => getComputedStyle(field).appearance === 'base-select' && getComputedStyle(field, '::picker(select)').appearance === 'base-select';
  // Its options show at `place`, or no more: `select:open`, here and for the page's rules.
  function tellOpen(id, place) {
    N.setState(id, STATE_MODAL, place !== '');
    hostProperty(id, 'picker', place);
  }
  // Under the list or over it, where there is the most room; along its start edge.
  function placePicker(id) {
    const rect = wrap(id).getBoundingClientRect(), vh = viewport[1];
    const above = Math.max(0, rect.top), below = Math.max(0, vh - rect.bottom), up = above > below;
    const place = `${rect.left} ${up ? '^' + (vh - rect.top) : rect.bottom} ${rect.width} ${up ? above : below}`;
    if (selectPopup.place === place) return;
    selectPopup.place = place;
    tellOpen(id, place);
  }
  function openPicker(id, options, selected) {
    focusElement(id, true);
    if (focused !== id || !canPick(id)) return;
    const entries = options.map((option) => ({ source: wrap(option), row: null, enabled: canChoose(option), y: 0 }));
    selectPopup = { id, panel: null, saved: [], entries, current: null, place: '' };
    placePicker(id);
    // (One wider than the room at its right ends where its list does.)
    const [vw] = viewport, rect = wrap(id).getBoundingClientRect();
    const right = Math.max(...options.map((o) => wrap(o).getBoundingClientRect().right));
    if (right > vw && rect.right > vw / 2) {
      const width = right - rect.left + 1;
      selectPopup.place = selectPopup.place.replace(/^\S+/, String(Math.max(0, rect.right - width)));
      hostProperty(id, 'picker', selectPopup.place);
    }
    markChoice(selectPopup, entries.find((e) => e.enabled && idOf(e.source) === selected) || entries.find((e) => e.enabled), true);
  }
  function closePicker() {
    const { id } = selectPopup, inside = focused && focused !== id && flatWithin(id, focused);
    selectPopup = null;
    tellOpen(id, '');
    if (inside) focusElement(id, true);
  }
  // Whether an element is in the picker that is open: not its list, nor the button in it.
  function inPicker(id) {
    if (!selectPopup || selectPopup.panel || id === selectPopup.id || !flatWithin(selectPopup.id, id)) return false;
    const first = wrap(selectPopup.id).firstElementChild;
    return !(first && isHtml(idOf(first), 'button') && flatWithin(idOf(first), id));
  }
  // `<selectedcontent>`, in such a list's button: a copy of what its chosen option holds (HTML §4.10.7).
  function copySelected(select) {
    if (!select) return;
    for (const to of wrap(select).querySelectorAll('selectedcontent')) {
      const option = displayedOption(select);
      const from = option ? wrap(option) : null;
      if ((from ? from.innerHTML : '') !== to.innerHTML) to.replaceChildren(...(from ? from.cloneNode(true).childNodes : []));
    }
  }
  // Those the page was read with: a parser puts them in with nothing told of it.
  function copyAllSelected() {
    const all = N.elements(mainDocument, 1, 'selectedcontent');
    if (!all.length) return;
    hasSelectedContent = true;
    for (const id of all) for (let n = N.parent(id); n; n = N.parent(n)) if (isHtml(n, 'select')) { copySelected(n); break; }
  }
  function openSelectPopup(id) {
    if (selectPopup?.id === id) return;
    closeSelectPopup();
    if (!canPick(id) || !bodyOf(mainDocument) || inDocument(id) !== mainDocument) return;
    const field = wrap(id);
    const rect = field.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const options = optionsOf(id).filter(optionVisible);
    if (!options.some(canChoose)) return;
    const selected = displayedOption(id);
    if (drawsPicker(field)) { openPicker(id, options, selected); return; }
    const panel = makeElement('div');
    do { panel.id = 'lf-options-' + (++selectSerial); } while (N.elements(mainDocument, 3, panel.id).length);
    panel.setAttribute('role', 'listbox');
    const label = getA(id, 'aria-labelledby');
    if (label) panel.setAttribute('aria-labelledby', label);
    else panel.setAttribute('aria-label', getA(id, 'aria-label') || field.labels?.[0]?.textContent.trim() || field.name || 'Options');
    const style = getComputedStyle(field);
    // (`normal`, a page that says nothing of it: light, whatever the user's theme (CSS Color Adjust 1, 2.1).)
    const dark = isDark(style);
    // A page with LilyFrame's own colours has a list in their manner; any other, a list as Chromium's: the field's font and
    // colours, its rows close together, against the field.
    const themed = getComputedStyle(wrap(documentElementOf(mainDocument))).getPropertyValue('--lf-surface').trim() !== '';
    const font = themed ? Math.max(14, parseFloat(style.fontSize) || 16) : parseFloat(style.fontSize) || 13.3333;
    const line = themed ? Math.max(36, Math.ceil(font * 1.5) + 10) : Math.ceil(font * 1.2) + 4;
    const edges = themed ? 10 : 2;
    const inset = themed ? '0 12px' : '0 4px';
    const entries = [];
    let content = edges, lastGroup = 0;
    for (const option of options) {
      const group = N.parent(option);
      if (group !== id && group !== lastGroup && getA(group, 'label')) {
        const heading = makeElement('div');
        heading.textContent = getA(group, 'label');
        const tall = themed ? 28 : line;
        heading.style.cssText = 'display:block;height:' + tall + 'px;line-height:' + tall + 'px;padding:' + inset + ';'
          + (themed ? 'font-size:0.875em;font-weight:600;opacity:0.75' : 'font-weight:bold;white-space:nowrap');
        panel.append(heading);
        content += tall;
      }
      lastGroup = group;
      const row = makeElement('div');
      row.id = panel.id + '-' + entries.length;
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', String(option === selected));
      const enabled = canChoose(option);
      if (!enabled) row.setAttribute('aria-disabled', 'true');
      row.style.cssText = 'display:flex;align-items:center;box-sizing:border-box;height:' + line + 'px;padding:' + inset + ';'
        + (themed ? 'border-radius:5px;' : group !== id ? 'padding-left:' + font + 'px;' : '')
        + (enabled ? (themed ? 'cursor:pointer' : 'cursor:default') : 'opacity:0.55;cursor:default');
      const text = makeElement('span');
      text.style.cssText = 'flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
      const source = wrap(option);
      text.textContent = source.label || source.text;
      row.append(text);
      if (themed && option === selected) {
        const tick = makeElement('span');
        tick.setAttribute('aria-hidden', 'true');
        tick.textContent = '✓';
        row.append(tick);
      }
      // (The page's colours of the option itself, which it gives where the field's would not be read on the list.)
      const look = themed ? null : getComputedStyle(source);
      const paper = look && !CLEAR.test(look.backgroundColor) ? look.backgroundColor : 'transparent';
      const ink = look ? look.color : 'inherit';
      if (look) {
        row.style.backgroundColor = paper;
        row.style.color = ink;
      }
      // Keep the option wrapper alive while the page can remove or replace it.
      entries.push({ source, row, enabled, paper, ink, y: content - edges });
      panel.append(row);
      content += line;
    }
    const [vw, vh] = viewport;
    const width = Math.min(Math.max(1, vw - 16), Math.max(rect.width, themed ? 184 : 0, ...(themed ? [] : [widest(entries, style) + 10])));
    const left = Math.max(8, Math.min(rect.left, vw - width - 8));
    // Leave room between the field's focus outline and the list on either side.
    const gap = themed ? 9 : 0;
    const above = rect.top - gap - 8, below = vh - rect.bottom - gap - 8;
    const height = Math.min(content, themed ? 320 : edges + 20 * line, Math.max(1, vh - 16), Math.max(line + edges, above, below));
    const top = Math.max(8, Math.min(vh - height - 8, height <= below ? rect.bottom + gap : rect.top - height - gap));
    panel.style.cssText = 'display:block;position:fixed;z-index:2147483647;box-sizing:border-box;overflow:auto;'
      + (themed ? 'padding:4px;margin:0;border-radius:10px;user-select:none;box-shadow:0 5px 16px rgba(0,0,0,0.12);'
        : 'padding:0;margin:0;user-select:none;text-align:left;box-shadow:0 2px 6px rgba(0,0,0,0.2);')
      + 'left:' + left + 'px;top:' + top + 'px;width:' + width + 'px;height:' + height + 'px;font-size:' + font + 'px;'
      + (themed ? 'color:var(--lf-text,' + (dark ? '#f5f6fb' : '#1b2233') + ');'
        + 'background:var(--lf-surface);'
        + 'border:1px solid var(--lf-border,' + (dark ? '#676e80' : '#cdd2dd') + ')'
        : 'color:' + style.color + ';background:' + (CLEAR.test(style.backgroundColor) ? (dark ? '#3b3b3b' : 'white') : style.backgroundColor) + ';'
        + 'border:1px solid ' + (dark ? '#858585' : '#767676'));
    if (style.fontFamily) panel.style.fontFamily = style.fontFamily;
    if (!themed) for (const name of ['fontWeight', 'fontStyle', 'letterSpacing']) if (style[name]) panel.style[name] = style[name];
    const saved = ['aria-expanded', 'aria-controls', 'aria-activedescendant'].map(name => [name, getA(id, name)]);
    const p = { id, panel, saved, line, edges, height, content, current: null, entries,
      highlight: themed ? 'var(--lf-primarySoft,' + (dark ? '#374764' : '#e5eeff') + ')' : dark ? '#99c8ff' : '#1967d2',
      highlightText: themed ? 'var(--lf-onPrimarySoft,' + (dark ? '#ecf1ff' : '#163d89') + ')' : dark ? '#3b3b3b' : 'white' };
    // Suppress the press's focus transfer, including when clicking a group's heading.
    panel.addEventListener('mousedown', e => e.preventDefault());
    for (const entry of entries) if (entry.enabled) {
      entry.row.addEventListener('mousemove', () => {
        if (selectPopup === p && p.current !== entry) markChoice(p, entry, false);
      });
      entry.row.addEventListener('click', e => {
        if (selectPopup === p && eventTrusted.has(e) && !e.defaultPrevented) commitChoice(id, idOf(entry.source));
      });
    }
    focusElement(id, true);
    if (focused !== id || !canPick(id)) return;
    selectPopup = p;
    tellOpen(id, '0 0 0 0');
    wrap(bodyOf(mainDocument)).append(panel);
    // (Over a modal dialog or a popover its select is in.)
    hostProperty(idOf(panel), 'topLayer', true);
    setA(id, 'aria-expanded', 'true');
    setA(id, 'aria-controls', panel.id);
    markChoice(p, entries.find(e => e.enabled && idOf(e.source) === selected) || entries.find(e => e.enabled), true);
  }
  function selectKey(id, key, alt) {
    if (!canPick(id)) return false;
    const p = selectPopup?.id === id ? selectPopup : null;
    if (!p && getA(id, 'aria-expanded') === 'true') return false;
    if (p && (key === 'Escape' || key === 'Tab')) {
      closeSelectPopup();
      return key !== 'Tab'; // Let the usual focus traversal handle Tab.
    }
    if (key === 'F4' || key === 'Enter' || key === ' ' || (alt && (key === 'ArrowDown' || key === 'ArrowUp'))) {
      if (p) commitChoice(id, p.current ? idOf(p.current.source) : 0);
      else openSelectPopup(id);
      return true;
    }
    const typeAhead = key?.length === 1;
    if (alt || (!typeAhead && !['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(key))) return false;
    const choices = p ? p.entries.filter(e => e.enabled) : optionsOf(id).filter(canChoose);
    if (!choices.length) return false;
    const state = p || control(id);
    const index = choices.indexOf(p ? p.current : displayedOption(id));
    const last = choices.length - 1;
    let next;
    if (typeAhead) {
      // Repeating a letter cycles through matches. A longer prefix includes the current row.
      const letter = key.toLowerCase();
      const prefix = clock - state.typedAt < 700 && state.prefix !== letter ? state.prefix + letter : letter;
      state.prefix = prefix;
      state.typedAt = clock;
      for (let i = 0; i < choices.length; i++) {
        const pos = (Math.max(0, index + (prefix.length === 1 ? 1 : 0)) + i) % choices.length;
        const source = p ? choices[pos].source : wrap(choices[pos]);
        if ((source.label || source.text).trimStart().toLowerCase().startsWith(prefix)) { next = pos; break; }
      }
      if (next === undefined) return true;
    } else {
      state.prefix = '';
      next = key === 'Home' ? 0 : key === 'End' ? last
        : key === 'ArrowDown' ? Math.min(last, index + 1) : index < 0 ? last : Math.max(0, index - 1);
    }
    if (p) markChoice(p, choices[next], true);
    else commitChoice(id, choices[next]);
    return true;
  }
  // ---- A list box (`multiple`, or a `size` over 1): the rows the user chooses. ----
  function chooseRow(list, option, { ctrlKey = false, shiftKey = false } = {}) {
    if (isDisabledControl(list) || !canChoose(option)) return;
    const rows = optionsOf(list), several = isMultiple(list), c = control(list);
    const was = rows.map(optionSelected);
    let chosen;
    if (several && shiftKey && rows.includes(c.anchor)) {
      const [a, b] = [rows.indexOf(c.anchor), rows.indexOf(option)].sort((x, y) => x - y);
      chosen = (o, i) => i >= a && i <= b && canChoose(o);
    } else {
      c.anchor = option;
      chosen = several && ctrlKey ? (o, i) => (o === option ? !was[i] : was[i]) : (o) => o === option;
    }
    let changed = false;
    rows.forEach((o, i) => { if (chosen(o, i) !== was[i]) { setSelectedState(o, !was[i], true); changed = true; } });
    if (!changed) return;
    changedByUser(list);
    fireSimple(list, 'input', { bubbles: true, composed: true });
    fireSimple(list, 'change', { bubbles: true });
  }
  // The arrows in it: the row after or before the last chosen.
  function rowKey(list, key, event) {
    if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(key) || isDisabledControl(list)) return false;
    const rows = optionsOf(list).filter(canChoose);
    if (!rows.length) return true;
    const at = rows.findLastIndex(optionSelected), last = rows.length - 1;
    const row = rows[key === 'Home' ? 0 : key === 'End' ? last : key === 'ArrowDown' ? Math.min(last, at + 1) : Math.max(0, at < 0 ? last : at - 1)];
    chooseRow(list, row, { shiftKey: event.shiftKey });
    wrap(row).scrollIntoView({ block: 'nearest' });
    return true;
  }
