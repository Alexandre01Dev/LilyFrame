// ---- What a control's value is held to (HTML §4.10.21), and a form kept from going by it. Read from the page at each
  // question: kept are only the page's own message (`customValidity`) and whether the user made the value (`edited`: its
  // length is held to nothing else). The compiler draws `:valid` and `:invalid` by the same rules (selector.rs), and is
  // told of what no attribute says (`refused`). ----
  const VALID = 1 << 16, INVALID = 1 << 17, IN_RANGE = 1 << 18, OUT_OF_RANGE = 1 << 19;
  const TEXTUAL = new Set(['text', 'search', 'tel', 'url', 'email', 'password']);
  const NEVER_REQUIRED = new Set(['hidden', 'range', 'color', 'submit', 'image', 'reset', 'button']);
  const DAY = 864e5, WEEK = 7 * DAY;
  // By type, what one of its `step` is worth in the numbers below, and the step without one.
  const STEPS = { __proto__: null, number: [1, 1], date: [DAY, 1], month: [1, 1], week: [WEEK, 1], time: [1e3, 60], 'datetime-local': [1e3, 60] };
  const dayAt = (y, m, d) => {
    const t = new Date(0).setUTCFullYear(+y, m - 1, +d), at = new Date(t);
    return at.getUTCMonth() === m - 1 && at.getUTCDate() === +d ? t : Number.NaN;
  };
  const hourAt = (h, m, s = '0', ms = '') => (h < 24 && m < 60 && s < 60 ? ((h * 60 + +m) * 60 + +s) * 1e3 + +ms.padEnd(3, '0') : Number.NaN);
  const weekAt = (y, w) => {
    const first = dayAt(y, 1, 4), at = first - (new Date(first).getUTCDay() + 6) % 7 * DAY + (w - 1) * WEEK;
    return w > 0 && new Date(at + 3 * DAY).getUTCFullYear() === +y ? at : Number.NaN;
  };
  const DATED = { __proto__: null,
    date: [/^(\d{4,})-(\d\d)-(\d\d)$/, dayAt],
    month: [/^(\d{4,})-(\d\d)$/, (y, m) => (m > 0 && m < 13 ? (y - 1970) * 12 + +m - 1 : Number.NaN)],
    week: [/^(\d{4,})-W(\d\d)$/, weekAt],
    time: [/^(\d\d):(\d\d)(?::(\d\d)(?:\.(\d{1,3}))?)?$/, hourAt],
    'datetime-local': [/^(\d{4,})-(\d\d)-(\d\d)[T ](\d\d):(\d\d)(?::(\d\d)(?:\.(\d{1,3}))?)?$/, (y, m, d, ...time) => dayAt(y, m, d) + hourAt(...time)],
  };
  /** The number a value of this type stands for: itself, months since 1970, or milliseconds; NaN for none. */
  function numberIn(type, text) {
    if (type === 'number') return numberOf(text) ?? Number.NaN;
    const [form, read] = DATED[type], parts = form.exec(text ?? '');
    return parts ? read(...parts.slice(1)) : Number.NaN;
  }
  const steppedType = (id) => { const type = isHtml(id, 'input') ? inputType(id) : ''; return type in STEPS ? type : null; };
  /** A control's value, `min` and `max` as numbers (NaN for none); null where they mean nothing. */
  function boundsOf(id) {
    const type = steppedType(id);
    if (type === null) return null;
    const min = numberIn(type, getA(id, 'min')), max = numberIn(type, getA(id, 'max'));
    // (A time's `max` before its `min` goes round midnight.)
    return { type, v: numberIn(type, inputValue(id)), min, max, round: type === 'time' && max < min };
  }
  /** The values on the steps on both sides of one that is on none; null for one that is, or that has no step. */
  function besideSteps(id) {
    const bounds = boundsOf(id);
    if (!bounds || numberIsNaN(bounds.v)) return null;
    const { type, v, min, max } = bounds, asked = getA(id, 'step'), [unit, usual] = STEPS[type];
    if (asked !== null && asciiLower(asked) === 'any') return null;
    let step = numberOf(asked);
    if (!(step > 0)) step = usual;
    else if (type === 'date' || type === 'month' || type === 'week') step = Math.max(1, Math.round(step));
    const given = numberIn(type, getA(id, 'value')), size = step * unit;
    const base = !numberIsNaN(min) ? min : !numberIsNaN(given) ? given : type === 'week' ? -3 * DAY : 0;
    // (As near as Blink asks: 0.3 is on the steps of 0.1.)
    const rest = Math.abs(v - base - size * Math.round((v - base) / size)), slack = size / 2 ** 24;
    if (rest <= slack || rest >= size - slack) return null;
    const places = Math.min(100, Math.max(decimalsOf(size), decimalsOf(base)));
    const at = (n) => +(base + n * size).toFixed(places);
    const turns = Math.floor((v - base) / size);
    return [at(turns), at(turns + 1)].filter((n) => !(n < min) && !(n > max));
  }
  // What is wrong with an address, as Blink says it: its message's name, and what the message quotes.
  function addressFault(address) {
    if (address === '') return ['noAddress'];
    const at = address.indexOf('@');
    if (at < 0) return ['noAt', address];
    if (at === 0) return ['noName', address];
    if (at === address.length - 1) return ['noDomain', address];
    const domain = address.slice(at + 1);
    let odd = /[^\w.!#$%&'*+/=?^`{|}~-]/u.exec(address.slice(0, at));
    if (odd) return ['oddName', odd[0]];
    // (A letter of another alphabet is written with these ones.)
    odd = /[^\p{L}\p{N}.-]/u.exec(domain);
    if (odd) return ['oddDomain', odd[0]];
    if (/^\.|\.\.|\.$/.test(domain)) return ['oddDot', domain];
    return domain.split('.').every((label) => /^[\p{L}\p{N}](?:[\p{L}\p{N}-]{0,61}[\p{L}\p{N}])?$/u.test(label)) ? null : ['address'];
  }
  const valuesOf = (id, type) => (type === 'email' && isMultiple(id) ? inputValue(id).split(',') : [inputValue(id)]);
  function typeFault(id) {
    const type = isHtml(id, 'input') ? inputType(id) : '';
    if ((type !== 'email' && type !== 'url') || inputValue(id) === '') return null;
    if (type === 'url') { try { new URL(inputValue(id)); return null; } catch { return ['url']; } }
    for (const address of valuesOf(id, type)) { const fault = addressFault(address); if (fault) return fault; }
    return null;
  }
  const patterns = new Map(); // a `pattern` as it is written -> its expression, null for one that is none
  function patternOf(text) {
    let made = patterns.get(text);
    if (made === undefined) {
      if (patterns.size > 64) patterns.clear();
      try { new RegExp(text, 'v'); made = new RegExp(`^(?:${text})$`, 'v'); } catch (e) {
        made = null;
        hostCall('console', ['warn', `Pattern attribute value ${text} is not a valid regular expression: ${e.message}`]);
      }
      patterns.set(text, made);
    }
    return made;
  }
  // The option that asks for a choice and is none: the first of a drop-down list, of no value, in no group.
  const asksChoice = (id, option) => !isMultiple(id) && (parseNonNegative(getA(id, 'size') ?? '') || 1) === 1
    && optionsOf(id)[0] === option && N.parent(option) === id && wrap(option).value === '';
  const typedLength = (id) => {
    const area = isHtml(id, 'textarea');
    if (!controls.get(id)?.edited || !area && !(isHtml(id, 'input') && TEXTUAL.has(inputType(id)))) return null;
    const limit = (name) => parseNonNegative(getA(id, name) ?? '');
    return { is: (area ? textareaValue(id) : inputValue(id)).length, most: limit('maxlength'), least: limit('minlength') };
  };
  const isNumber = (n) => typeof n === 'number' && n >= 0;
  const FAULTS = {
    valueMissing(id) {
      if (getA(id, 'required') === null && !(isHtml(id, 'input') && inputType(id) === 'radio')) return false;
      if (isHtml(id, 'select')) {
        if (isMultiple(id)) return !optionsOf(id).some(optionSelected);
        const chosen = displayedOption(id);
        return !chosen || asksChoice(id, chosen);
      }
      const open = () => getA(id, 'readonly') === null && !isDisabledControl(id);
      if (isHtml(id, 'textarea')) return open() && textareaValue(id) === '';
      if (!isHtml(id, 'input')) return false;
      const type = inputType(id);
      if (NEVER_REQUIRED.has(type)) return false;
      if (type === 'checkbox') return !checkedness(id);
      if (type === 'radio') { const group = radioGroup(id); return group.some((r) => getA(r, 'required') !== null) && !group.some(checkedness); }
      if (type === 'file') return !control(id).files?.length;
      return open() && inputValue(id) === '';
    },
    typeMismatch: (id) => typeFault(id) !== null,
    patternMismatch(id) {
      const pattern = getA(id, 'pattern'), type = pattern !== null && isHtml(id, 'input') ? inputType(id) : '';
      if (!TEXTUAL.has(type) || inputValue(id) === '') return false;
      const asked = patternOf(pattern);
      return asked !== null && !valuesOf(id, type).every((v) => asked.test(v));
    },
    tooLong(id) { const l = typedLength(id); return l !== null && isNumber(l.most) && l.is > l.most; },
    tooShort(id) { const l = typedLength(id); return l !== null && isNumber(l.least) && l.is > 0 && l.is < l.least; },
    rangeUnderflow(id) { const b = boundsOf(id); return b !== null && b.v < b.min && (!b.round || b.v > b.max); },
    rangeOverflow(id) { const b = boundsOf(id); return b !== null && b.v > b.max && (!b.round || b.v < b.min); },
    stepMismatch: (id) => besideSteps(id) !== null,
    // (What is no number is not kept: the control holds nothing.)
    badInput: () => false,
    customError: (id) => !!controls.get(id)?.customValidity,
  };
  const FAULT_NAMES = Object.keys(FAULTS);
  const faultOf = (id) => FAULT_NAMES.find((name) => FAULTS[name](id));
  const validityNodes = new WeakMap(), validities = new WeakMap(); // a ValidityState -> its control; the other way
  class ValidityState {
    constructor() { throw new TypeError('Illegal constructor'); }
    get valid() { return faultOf(validityNodes.get(this)) === undefined; }
  }
  for (const name of FAULT_NAMES) Object.defineProperty(ValidityState.prototype, name, { get() { return FAULTS[name](validityNodes.get(this)); }, enumerable: true, configurable: true });
  Object.defineProperty(ValidityState.prototype, 'valid', { enumerable: true });
  Object.defineProperty(ValidityState.prototype, Symbol.toStringTag, { value: 'ValidityState', configurable: true });
  function validityOf(id) {
    return perNode(validities, id, () => { const v = Object.create(ValidityState.prototype); validityNodes.set(v, id); return v; });
  }
  /** Whether a control is one whose value is checked. */
  function isValidated(id) {
    if (N.kind(id) !== 1 || N.ns(id) !== 1) return false;
    const local = localNameOf(id);
    if (local === 'button') { if (asciiLower(getA(id, 'type') ?? (commands(id) ? 'button' : 'submit')).match(/^(?:button|reset)$/)) return false; }
    else if (local === 'input') { if (['hidden', 'image', 'reset', 'button'].includes(inputType(id)) || getA(id, 'readonly') !== null) return false; }
    else if (local === 'textarea') { if (getA(id, 'readonly') !== null) return false; }
    else if (local !== 'select') return false;
    for (let p = N.parent(id); p; p = N.parent(p)) if (isHtml(p, 'datalist')) return false;
    return !isDisabledControl(id);
  }
  const isRefused = (id) => isValidated(id) && faultOf(id) !== undefined;
  // `invalid` at each control that is refused; those whose event no script cancelled.
  function invalidAmong(ids) {
    const refused = ids.filter(isRefused);
    return { refused, unhandled: refused.filter((id) => fireSimple(id, 'invalid', { cancelable: true })) };
  }
  function checkValidityOf(ids, report) {
    const { refused, unhandled } = invalidAmong(ids);
    if (report) reportRefused(unhandled);
    return refused.length === 0;
  }
  /** The user brought to the first control that can be shown to them, and told of it there. */
  function reportRefused(ids) {
    let shown = false;
    for (const id of ids) {
      if (!isConnected(id)) continue;
      if (!isFocusable(id) || !canShow(id)) hostCall('console', ['error', `An invalid form control with name='${getA(id, 'name') ?? ''}' is not focusable.`]);
      else if (!shown) {
        shown = true;
        wrap(id).scrollIntoView({ block: 'nearest' });
        focusElement(id);
        if (isRefused(id)) showMessage(id);
      }
    }
  }

  // The host is told of a value refused for what no attribute of its page says.
  function tellRefused(id) {
    const c = controls.get(id);
    if (!c) return;
    const on = !!c.customValidity || FAULTS.tooLong(id) || FAULTS.tooShort(id) || !!c.dirty && FAULTS.stepMismatch(id);
    if (on === !!c.refused) return;
    c.refused = on;
    hostProperty(id, 'refused', on);
  }
  const HELD_BY = new Set(['type', 'value', 'min', 'max', 'step', 'minlength', 'maxlength']);

  // The native selectors do not know these rules: asked for `:invalid`, they answer nothing until each control of the tree
  // is marked, for that question alone.
  const NAMES_VALIDITY = /:(?:in)?valid|-range/i;
  function askValidity(id, selectors, ask) {
    if (!NAMES_VALIDITY.test(selectors)) return null;
    const root = N.root(id), all = (tag) => N.elements(root, 1, tag), refused = new Set();
    N.setState(0, VALID, true);
    try {
      for (const tag of ['input', 'select', 'textarea', 'button']) for (const e of all(tag)) {
        if (!isValidated(e)) continue;
        const wrong = faultOf(e) !== undefined, b = boundsOf(e);
        if (wrong) refused.add(e);
        N.setState(e, wrong ? INVALID : VALID, true);
        if (b ? !numberIsNaN(b.min) || !numberIsNaN(b.max) : isSlider(e)) N.setState(e, FAULTS.rangeUnderflow(e) || FAULTS.rangeOverflow(e) ? OUT_OF_RANGE : IN_RANGE, true);
      }
      for (const f of all('form')) N.setState(f, formElements(f).some((e) => refused.has(e)) ? INVALID : VALID, true);
      for (const f of all('fieldset')) N.setState(f, [...refused].some((e) => N.contains(f, e)) ? INVALID : VALID, true);
      return ask();
    } finally { N.setState(0, VALID, false); }
  }

  // ---- What the user is told, in the language of the system: Chromium's words. ----
  const SAID = {
    en: {
      noAddress: () => 'Please enter a non-empty email address.', address: () => 'Please enter an email address.', url: () => 'Please enter a URL.',
      noAt: (a) => `Please include an '@' in the email address. '${a}' is missing an '@'.`,
      noName: (a) => `Please enter a part followed by '@'. '${a}' is incomplete.`,
      noDomain: (a) => `Please enter a part following '@'. '${a}' is incomplete.`,
      oddName: (c) => `A part followed by '@' should not contain the symbol '${c}'.`,
      oddDomain: (c) => `A part following '@' should not contain the symbol '${c}'.`,
      oddDot: (d) => `'.' is used at a wrong position in '${d}'.`,
      missing: () => 'Please fill out this field.', checkbox: () => 'Please check this box if you want to proceed.',
      radio: () => 'Please select one of these options.', select: () => 'Please select an item in the list.',
      file: (several) => (several ? 'Please select one or more files.' : 'Please select a file.'),
      pattern: () => 'Please match the requested format.',
      tooLong: (n, is) => `Please shorten this text to ${n} characters or less (you are currently using ${is} character${is === 1 ? '' : 's'}).`,
      tooShort: (n, is) => `Please lengthen this text to ${n} characters or more (you are currently using ${is} character${is === 1 ? '' : 's'}).`,
      least: (v, dated) => (dated ? `Value must be ${v} or later.` : `Value must be greater than or equal to ${v}.`),
      most: (v, dated) => (dated ? `Value must be ${v} or earlier.` : `Value must be less than or equal to ${v}.`),
      between: (a, b) => `Value must be between ${a} and ${b}.`,
      steps: (a, b) => `Please enter a valid value.${b !== undefined ? ` The two nearest valid values are ${a} and ${b}.` : a !== undefined ? ` The nearest valid value is ${a}.` : ''}`,
      week: (w, y) => `Week ${w}, ${y}`, day: (d, m, y) => `${m}/${d}/${y}`, at: ', ',
      time: (h, rest) => `${h % 12 || 12}${rest} ${h < 12 ? 'AM' : 'PM'}`,
      cancel: 'Cancel', page: 'This page', files: (n) => `${n} files`,
      months: 'January February March April May June July August September October November December'.split(' '),
    },
    fr: {
      noAddress: () => 'Veuillez saisir une adresse e-mail.', address: () => 'Veuillez saisir une adresse e-mail.', url: () => 'Veuillez saisir une URL.',
      noAt: (a) => `Veuillez inclure « @ » dans l’adresse e-mail. Il manque un symbole « @ » dans « ${a} ».`,
      noName: (a) => `Veuillez saisir la partie précédant le symbole « @ ». L’adresse « ${a} » est incomplète.`,
      noDomain: (a) => `Veuillez saisir la partie suivant le symbole « @ ». L’adresse « ${a} » est incomplète.`,
      oddName: (c) => `La partie précédant le symbole « @ » ne doit pas contenir le symbole « ${c} ».`,
      oddDomain: (c) => `La partie suivant le symbole « @ » ne doit pas contenir le symbole « ${c} ».`,
      oddDot: (d) => `Le symbole « . » est mal placé dans « ${d} ».`,
      missing: () => 'Veuillez renseigner ce champ.', checkbox: () => 'Veuillez cocher cette case si vous souhaitez continuer.',
      radio: () => 'Veuillez sélectionner l’une de ces options.', select: () => 'Veuillez sélectionner un élément dans la liste.',
      file: (several) => (several ? 'Veuillez sélectionner un ou plusieurs fichiers.' : 'Veuillez sélectionner un fichier.'),
      pattern: () => 'Veuillez respecter le format requis.',
      tooLong: (n, is) => `Veuillez raccourcir ce texte à ${n} caractères au maximum (il en compte ${is}).`,
      tooShort: (n, is) => `Veuillez allonger ce texte à ${n} caractères au minimum (il en compte ${is}).`,
      least: (v, dated) => (dated ? `La valeur doit être ${v} ou plus tard.` : `La valeur doit être supérieure ou égale à ${v}.`),
      most: (v, dated) => (dated ? `La valeur doit être ${v} ou plus tôt.` : `La valeur doit être inférieure ou égale à ${v}.`),
      between: (a, b) => `La valeur doit être comprise entre ${a} et ${b}.`,
      steps: (a, b) => `Veuillez saisir une valeur valide.${b !== undefined ? ` Les deux valeurs valides les plus proches sont ${a} et ${b}.` : a !== undefined ? ` La valeur valide la plus proche est ${a}.` : ''}`,
      week: (w, y) => `semaine ${w}, ${y}`, day: (d, m, y) => `${d}/${m}/${y}`, at: ' ',
      time: (h, rest) => twoDigits(h) + rest,
      cancel: 'Annuler', page: 'Cette page', files: (n) => `${n} fichiers`,
      months: 'janvier février mars avril mai juin juillet août septembre octobre novembre décembre'.split(' '),
    },
  };
  const wordsSaid = () => SAID[pageLanguages[0].split('-')[0]] ?? SAID.en;
  const twoDigits = (n) => String(n).padStart(2, '0');
  // A number of `numberIn` as the user writes it.
  function asWritten(type, n) {
    const say = wordsSaid();
    if (type === 'number') return say === SAID.fr ? String(n).replace('.', ',') : String(n);
    if (type === 'month') return `${say.months[(n % 12 + 12) % 12]} ${1970 + Math.floor(n / 12)}`;
    const at = new Date(type === 'week' ? n + 3 * DAY : n), y = at.getUTCFullYear();
    if (type === 'week') return say.week(twoDigits(Math.round((n - weekAt(y, 1)) / WEEK) + 1), y);
    const seconds = at.getUTCSeconds(), time = say.time(at.getUTCHours(), ':' + twoDigits(at.getUTCMinutes()) + (seconds ? ':' + twoDigits(seconds) : ''));
    const day = say.day(twoDigits(at.getUTCDate()), twoDigits(at.getUTCMonth() + 1), y);
    return type === 'time' ? time : type === 'date' ? day : day + say.at + time;
  }
  function validationMessageOf(id) {
    const fault = isValidated(id) ? controls.get(id)?.customValidity ? 'customError' : faultOf(id) : undefined;
    const say = wordsSaid();
    switch (fault) {
      case undefined: return '';
      case 'customError': return controls.get(id).customValidity;
      case 'valueMissing': {
        const kind = isHtml(id, 'input') ? inputType(id) : localNameOf(id);
        return (Object.hasOwn(say, kind) && ['checkbox', 'radio', 'file', 'select'].includes(kind) ? say[kind] : say.missing)(getA(id, 'multiple') !== null);
      }
      case 'typeMismatch': { const [name, quoted] = typeFault(id); return say[name](quoted); }
      case 'patternMismatch': return say.pattern();
      case 'tooLong': { const l = typedLength(id); return say.tooLong(l.most, l.is); }
      case 'tooShort': { const l = typedLength(id); return say.tooShort(l.least, l.is); }
      case 'stepMismatch': return say.steps(...besideSteps(id).map((n) => asWritten(steppedType(id), n)));
    }
    const b = boundsOf(id), min = numberIsNaN(b.min) ? '' : asWritten(b.type, b.min), max = numberIsNaN(b.max) ? '' : asWritten(b.type, b.max);
    return b.round ? say.between(min, max) : fault === 'rangeUnderflow' ? say.least(min, b.type !== 'number') : say.most(max, b.type !== 'number');
  }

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
    const style = getComputedStyle(wrap(id)), dark = isDark(style), said = validationMessageOf(id);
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
    const title = FAULTS.patternMismatch(id) && !FAULTS.customError(id) ? getA(id, 'title') : null;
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
    if (!panel.isConnected || !isConnected(id) || !isRefused(id)) { closeMessage(); return; }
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
