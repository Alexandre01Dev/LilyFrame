// ---- What the user is told of a field that keeps its form (its judgement: 03-html.js, `judged`), and the few words of the
  // bridge's own, in the language of the system. ----
  const SAID = {
    en: { cancel: 'Cancel', page: 'This page', files: (n) => `${n} files` },
    fr: { cancel: 'Annuler', page: 'Cette page', files: (n) => `${n} fichiers` },
  };
  const wordsSaid = () => SAID[pageLanguages[0].split('-')[0]] ?? SAID.en;

  // The message under the control that keeps a form: one at a time, until the user answers it, leaves or has read it.
  let message = null; // { id, panel, tip, timer }
  function closeMessage() {
    if (!message) return;
    const { panel, timer } = message;
    message = null;
    timers.delete(timer);
    panel.remove();
  }
  function showMessage(id) {
    closeMessage();
    if (inDocument(id) !== mainDocument || !bodyOf(mainDocument)) return;
    const style = getComputedStyle(wrap(id)), dark = isDark(style), said = toldOf(id);
    const part = (tag, css, text) => { const e = makeElement(tag); e.style.cssText = css; if (text) e.textContent = text; return e; };
    const paper = `var(--lf-surface,${dark ? '#3b3b3b' : 'white'})`, line = `1px solid var(--lf-border,${dark ? '#676e80' : '#c4c7cc'})`;
    const panel = part('div', 'display:flex;position:fixed;z-index:2147483647;box-sizing:border-box;gap:8px;align-items:flex-start;margin:0;padding:8px 12px;'
      + 'max-width:320px;border-radius:6px;pointer-events:none;user-select:none;text-align:left;font:400 13px/20px system-ui,sans-serif;letter-spacing:normal;'
      + `color:var(--lf-text,${dark ? '#f5f6fb' : '#1b2233'});background:${paper};border:${line};box-shadow:0 3px 12px rgba(0,0,0,0.25)`);
    panel.setAttribute('role', 'alert');
    const tip = part('div', `display:block;position:absolute;width:10px;height:10px;background:${paper};transform:rotate(45deg)`);
    const mark = part('span', 'flex:none;width:20px;height:20px;border-radius:4px;background:#e8710a;color:white;font-weight:700;text-align:center', '!');
    mark.setAttribute('aria-hidden', 'true');
    const text = part('div', 'display:block;min-width:0;overflow-wrap:anywhere', said);
    const title = judged(id)[0] & 1 << VALIDITY.indexOf('patternMismatch') && !customMessages.has(id) ? getA(id, 'title') : null;
    if (title) text.append(part('div', 'display:block;opacity:0.8', title));
    panel.append(tip, mark, text);
    // (As long as Blink leaves it.)
    message = { id, panel, tip, line, timer: addInternalTimer(closeMessage, Math.max(5000, 50 * said.length)) };
    wrap(bodyOf(mainDocument)).append(panel);
    hostProperty(idOf(panel), 'topLayer', true);
    placeMessage();
  }
  function placeMessage() {
    const { id, panel, tip, line } = message;
    if (!panel.isConnected || !isConnected(id) || isRight(judged(id))) { closeMessage(); return; }
    const rect = wrap(id).getBoundingClientRect(), box = panel.getBoundingClientRect(), [vw, vh] = viewport;
    if (rect.bottom <= 0 || rect.top >= vh || !rect.width) { closeMessage(); return; }
    const under = rect.bottom + 8 + box.height <= vh || rect.top < vh - rect.bottom;
    const middle = rect.left + Math.min(rect.width / 2, 24), left = Math.max(8, Math.min(middle - 24, vw - box.width - 8));
    const top = under ? rect.bottom + 8 : rect.top - 8 - box.height;
    const place = `${left} ${top} ${middle}`;
    if (message.place === place) return;
    message.place = place;
    panel.style.left = left + 'px';
    panel.style.top = top + 'px';
    tip.style.left = Math.max(6, Math.min(middle - left - 5, box.width - 18)) + 'px';
    tip.style.top = under ? '-6px' : 'auto';
    tip.style.bottom = under ? 'auto' : '-6px';
    tip.style.borderTop = tip.style.borderLeft = under ? line : 'none';
    tip.style.borderBottom = tip.style.borderRight = under ? 'none' : line;
  }
