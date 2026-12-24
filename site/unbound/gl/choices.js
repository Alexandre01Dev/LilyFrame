// The list of a `<select>`, as LilyFrame shows one from its scripts (lilyframe-jsbridge/src/dom/js/0895-select.js): elements of the page,
// over everything in it. While it is open the pointer and the keys are its own; the page hears of a choice, nothing else.

const GAP = 9, EDGE = 8, MOST = 320, SOON = 700;
/** What can be chosen: neither it nor its group is hidden or off. */
const shown = option => !option.hasAttribute('hidden') && !option.parentElement.hasAttribute('hidden');
const free = option => shown(option) && !option.hasAttribute('disabled') && !option.parentElement.matches('optgroup[disabled]');
const one = select => select?.matches?.('select:not([multiple]):not(:disabled)') && select.size <= 1;

export class Choices {
  /** `told(select, type)` says an event to the page. */
  constructor(doc, told) { Object.assign(this, { doc, told, select: null, panel: null, rows: [], at: -1, typed: '', time: 0, mine: false }); }

  /** Something the visitor did: true when it is for the list, and not for the page. */
  hear(type, e) {
    if (type === 'pointerdown') this.mine = false;                        // whose the press is, until its click
    if (!this.panel) return this.mine && /^(pointerup|(dbl|aux)?click|contextmenu)$/.test(type);
    const node = this.doc.$node(e.target), inside = this.panel.contains(node), at = inside ? this.rows.findIndex(({ row }) => row.contains(node)) : -1;
    switch (type) {
      case 'pointermove': if (at >= 0 && !e.still) this.mark(at); return true;
      case 'pointerdown': this.mine = inside || this.select.contains(node); if (!inside) this.close(); return this.mine;
      // Pressed on the field and let go on a row chooses it too.
      case 'pointerup': this.mine ||= inside; if (at >= 0) this.choose(at); return this.mine;
      case 'keydown': return this.key(e);
      case 'keyup': return true;
      case 'wheel': if (!inside) this.close(); return false;
      case 'keys': if (!e.on) this.close(); return false;
      case 'resize': this.close(); return false;
    }
    return this.mine;
  }

  /** What a press, or a key, does by itself on a closed list. */
  begin(type, e) {
    const select = type === 'pointerdown' ? !e.button && this.doc.$node(e.target)?.closest?.('select') : type === 'keydown' && this.doc.$focused;
    if (!one(select)) return false;
    if (type === 'pointerdown' || opens(e)) { this.open(select); return type === 'keydown'; }
    const options = select.options.filter(free), next = e.altKey || e.ctrlKey || e.metaKey ? -1 : this.next(e.key, options, options.findIndex(option => option.selected));
    if (next >= 0) this.take(select, options[next]);
    return next >= 0;
  }
  key(e) {
    if (e.key === 'Escape' || e.key === 'Tab') { this.close(); return e.key === 'Escape'; }
    if (opens(e)) { this.choose(this.at); return true; }
    const can = this.rows.filter(({ option }) => free(option)), next = this.next(e.key, can.map(({ option }) => option), can.indexOf(this.rows[this.at]));
    if (next >= 0) this.mark(this.rows.indexOf(can[next]), true);
    return true;
  }
  /** Where a key leads among those that can be chosen, from the one at `at`; -1: nowhere. */
  next(key, options, at) {
    const last = options.length - 1;
    if (key === 'Home') return Math.min(0, last);
    if (key === 'End') return last;
    if (key === 'ArrowDown') return Math.min(last, at + 1);
    if (key === 'ArrowUp') return Math.min(last, Math.max(0, at - 1));
    if (key.length !== 1) return -1;
    // Letters typed soon after one another are the start of a name; the same one again goes on to the next.
    const letter = key.toLowerCase(), now = Date.now();
    this.typed = now - this.time < SOON && this.typed !== letter ? this.typed + letter : letter;
    this.time = now;
    const from = Math.max(0, at) + (this.typed.length === 1 ? 1 : 0), found = options.findIndex((_, i) => options[(from + i) % options.length].label.toLowerCase().startsWith(this.typed));
    return found < 0 ? -1 : (from + found) % options.length;
  }

  // ---- The list ----
  open(select) {
    this.close();
    const { doc } = this, view = doc.defaultView, box = select.getBoundingClientRect(), options = select.options.filter(shown), style = view.getComputedStyle(select);
    if (!box.width || !options.some(free)) return;
    const scheme = style.colorScheme || '', dark = scheme.includes('dark') && (!scheme.includes('light') || view.matchMedia('(prefers-color-scheme: dark)').matches);
    const font = Math.max(14, parseFloat(style.fontSize) || 16), line = Math.max(36, Math.ceil(font * 1.5) + 10);
    const make = (css, text, into) => { const made = doc.createElement('div'); made.style.cssText = css; made.textContent = text; into?.append(made); return made; };
    const panel = make('', ''), rows = [];
    let high = 10, group = null;
    for (const option of options) {
      const around = option.parentElement;
      if (around !== group && around.localName === 'optgroup') { make('height:28px;line-height:28px;padding:0 12px;font-size:.875em;font-weight:600;opacity:.75', around.label || around.getAttribute('label') || '', panel); high += 28; }
      group = around;
      const row = make(`display:flex;align-items:center;box-sizing:border-box;height:${line}px;padding:0 12px;border-radius:5px;${free(option) ? 'cursor:pointer' : 'opacity:.55;cursor:default'}`, '', panel);
      make('flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap', option.label, row);
      if (option.selected) make('', '✓', row);
      rows.push({ option, row, y: high - 10 });
      high += line;
    }
    const { innerWidth, innerHeight } = view, width = Math.min(innerWidth - 2 * EDGE, Math.max(box.width, 184)), above = box.top - GAP - EDGE, below = innerHeight - box.bottom - GAP - EDGE;
    const height = Math.min(high, MOST, innerHeight - 2 * EDGE, Math.max(line + 10, above, below)), top = height <= below ? box.bottom + GAP : box.top - height - GAP;
    const place = { left: Math.max(EDGE, Math.min(box.left, innerWidth - width - EDGE)), top: Math.max(EDGE, Math.min(innerHeight - height - EDGE, top)), width, height };
    panel.style.cssText = `position:fixed;z-index:2147483647;box-sizing:border-box;overflow:auto;margin:0;padding:4px;border:1px solid ${dark ? '#676e80' : '#cdd2dd'};border-radius:10px;`
      + `background:${dark ? '#262a36' : '#fff'};color:${dark ? '#f5f6fb' : '#1b2233'};box-shadow:0 5px 16px rgba(0,0,0,.12);user-select:none;text-align:start;font:${font}px/1.5 ${style.fontFamily || 'sans-serif'};`
      + Object.entries(place).map(([name, value]) => `${name}:${value}px`).join(';');
    Object.assign(this, { select, panel, rows, at: -1, line, height, high, look: dark ? 'background:#374764;color:#ecf1ff' : 'background:#e5eeff;color:#163d89' });
    doc.body.append(panel);
    doc.$prop(panel, 'topLayer', true);          // over a dialog that its select is in
    select.setAttribute('aria-expanded', 'true');
    this.mark(Math.max(rows.findIndex(({ option }) => option.selected), 0), true);
  }
  close() {
    if (!this.panel) return;
    this.panel.remove();
    this.select.removeAttribute('aria-expanded');
    Object.assign(this, { select: null, panel: null, rows: [], at: -1 });
  }
  /** The row the pointer or the keys are on; `seen`: brought in sight. */
  mark(at, seen) {
    const { panel, rows, line, height, high } = this;
    if (at === this.at || !free(rows[at].option)) return;
    const paint = (row, [ground, ink]) => Object.assign(row.style, { backgroundColor: ground, color: ink });
    if (this.at >= 0) paint(rows[this.at].row, ['transparent', 'inherit']);
    paint(rows[at].row, this.look.match(/#\w+/g));
    this.at = at;
    if (!seen || height >= high) return;
    const { y } = rows[at], top = panel.scrollTop;
    if (y < top) panel.scrollTop = y; else if (y + line + 10 > top + height) panel.scrollTop = y + line + 10 - height;
  }
  choose(at) {
    const { select, rows } = this, option = rows[at]?.option;
    if (!option || !free(option)) return;
    this.close();
    this.take(select, option);
  }
  /** (A listener may have changed the list since it opened.) */
  take(select, option) {
    if (option.selected || option.closest('select') !== select) return;
    option.selected = true;
    this.told(select, 'input');
    this.told(select, 'change');
  }
}

const opens = e => e.key === 'Enter' || e.key === ' ' || e.key === 'F4' || (e.altKey && /^Arrow(Up|Down)$/.test(e.key));
