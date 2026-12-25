  // A scripted host has no OS picker. Keep the focus on the select and mirror the
  // pending option in a temporary listbox. The original options are never moved.
  let selectPopup = null;
  let selectSerial = 0;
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
    selectPopup = null;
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
    fireSimple(id, 'input', { bubbles: true, composed: true });
    fireSimple(id, 'change', { bubbles: true });
  }
  function markChoice(p, entry, scroll) {
    if (!entry || !entry.enabled) return;
    if (p.current && p.current !== entry) {
      p.current.row.style.backgroundColor = 'transparent';
      p.current.row.style.color = 'inherit';
    }
    p.current = entry;
    entry.row.style.backgroundColor = p.highlight;
    entry.row.style.color = p.highlightText;
    setA(p.id, 'aria-activedescendant', entry.row.id);
    if (!scroll || p.height >= p.content) return;
    const top = p.panel.scrollTop;
    if (entry.y < top) p.panel.scrollTop = entry.y;
    else if (entry.y + p.line + 10 > top + p.height) p.panel.scrollTop = entry.y + p.line + 10 - p.height;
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
    const panel = makeElement('div');
    do { panel.id = 'lf-options-' + (++selectSerial); } while (N.elements(mainDocument, 3, panel.id).length);
    panel.setAttribute('role', 'listbox');
    const label = getA(id, 'aria-labelledby');
    if (label) panel.setAttribute('aria-labelledby', label);
    else panel.setAttribute('aria-label', getA(id, 'aria-label') || field.labels?.[0]?.textContent.trim() || field.name || 'Options');
    const style = getComputedStyle(field);
    const dark = style.colorScheme === 'dark' || (style.colorScheme !== 'light' && colorScheme === 'dark');
    const font = Math.max(14, parseFloat(style.fontSize) || 16);
    const line = Math.max(36, Math.ceil(font * 1.5) + 10);
    const entries = [];
    let content = 10, lastGroup = 0;
    for (const option of options) {
      const group = N.parent(option);
      if (group !== id && group !== lastGroup && getA(group, 'label')) {
        const heading = makeElement('div');
        heading.textContent = getA(group, 'label');
        heading.style.cssText = 'display:block;height:28px;line-height:28px;padding:0 12px;font-size:0.875em;font-weight:600;opacity:0.75';
        panel.append(heading);
        content += 28;
      }
      lastGroup = group;
      const row = makeElement('div');
      row.id = panel.id + '-' + entries.length;
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', String(option === selected));
      const enabled = canChoose(option);
      if (!enabled) row.setAttribute('aria-disabled', 'true');
      row.style.cssText = 'display:flex;align-items:center;box-sizing:border-box;height:' + line + 'px;padding:0 12px;border-radius:5px;'
        + (enabled ? 'cursor:pointer' : 'opacity:0.55;cursor:default');
      const text = makeElement('span');
      text.style.cssText = 'flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap';
      const source = wrap(option);
      text.textContent = source.label || source.text;
      row.append(text);
      if (option === selected) {
        const tick = makeElement('span');
        tick.setAttribute('aria-hidden', 'true');
        tick.textContent = '✓';
        row.append(tick);
      }
      // Keep the option wrapper alive while the page can remove or replace it.
      entries.push({ source, row, enabled, y: content - 10 });
      panel.append(row);
      content += line;
    }
    const [vw, vh] = viewport;
    const width = Math.min(Math.max(1, vw - 16), Math.max(rect.width, 184));
    const left = Math.max(8, Math.min(rect.left, vw - width - 8));
    // Leave room between the field's focus outline and the list on either side.
    const gap = 9;
    const above = rect.top - gap - 8, below = vh - rect.bottom - gap - 8;
    const height = Math.min(content, 320, Math.max(1, vh - 16), Math.max(line + 10, above, below));
    const top = Math.max(8, Math.min(vh - height - 8, height <= below ? rect.bottom + gap : rect.top - height - gap));
    panel.style.cssText = 'display:block;position:fixed;z-index:2147483647;box-sizing:border-box;overflow:auto;'
      + 'padding:4px;margin:0;border-radius:10px;user-select:none;box-shadow:0 5px 16px rgba(0,0,0,0.12);'
      + 'left:' + left + 'px;top:' + top + 'px;width:' + width + 'px;height:' + height + 'px;font-size:' + font + 'px;'
      + 'color:var(--lf-text,' + (dark ? '#f5f6fb' : '#1b2233') + ');'
      + 'background:var(--lf-surface,' + (dark ? '#262a36' : 'white') + ');'
      + 'border:1px solid var(--lf-border,' + (dark ? '#676e80' : '#cdd2dd') + ')';
    if (style.fontFamily) panel.style.fontFamily = style.fontFamily;
    const saved = ['aria-expanded', 'aria-controls', 'aria-activedescendant'].map(name => [name, getA(id, name)]);
    const p = { id, panel, saved, line, height, content, current: null, entries,
      highlight: 'var(--lf-primarySoft,' + (dark ? '#374764' : '#e5eeff') + ')',
      highlightText: 'var(--lf-onPrimarySoft,' + (dark ? '#ecf1ff' : '#163d89') + ')' };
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
