  // ---- HTML's parsing methods (setHTML, the positional *HTML methods and their Unsafe forms, Document.parseHTML) and
  // the Sanitizer they use: its configuration, and what the safe methods always remove. ----

  const UNSAFE_ELEMENTS = new Set([HTML_NS + ' script', SVG_NS + ' script', HTML_NS + ' frame', HTML_NS + ' iframe', HTML_NS + ' object',
    HTML_NS + ' embed', SVG_NS + ' use', HTML_NS + ' frameset', HTML_NS + ' noscript', HTML_NS + ' noembed', HTML_NS + ' noframes',
    HTML_NS + ' template', HTML_NS + ' base', HTML_NS + ' meta', HTML_NS + ' link', HTML_NS + ' style', SVG_NS + ' style']);
  const URL_ATTRIBUTES = new Set(['href', 'src', 'action', 'formaction', 'xlink:href', 'data', 'srcdoc', 'poster', 'background', 'ping', 'cite']);
  const nameKey = (item, defaultNs) => {
    if (typeof item === 'string') return (defaultNs ?? '') + ' ' + item;
    if (item && typeof item === 'object') return (item.namespace === undefined ? defaultNs ?? '' : item.namespace ?? '') + ' ' + String(item.name);
    throw new TypeError('A sanitizer name is a string or { name, namespace }.');
  };
  const sanitizerConfigs = new WeakMap();
  function normalizeConfig(config) {
    const c = { elements: null, removeElements: new Set(), replaceWithChildrenElements: new Set(), attributes: null, removeAttributes: new Set(),
      comments: true, dataAttributes: true, elementAttributes: new Map() };
    if (!config) return c;
    if (config instanceof Sanitizer) return sanitizerConfigs.get(config);
    if (config.elements) {
      c.elements = new Set();
      for (const e of config.elements) {
        const k = nameKey(e, HTML_NS);
        c.elements.add(k);
        if (e && typeof e === 'object' && (e.attributes || e.removeAttributes))
          c.elementAttributes.set(k, { attributes: e.attributes ? new Set(e.attributes.map((a) => nameKey(a, ''))) : null,
            removeAttributes: new Set((e.removeAttributes || []).map((a) => nameKey(a, ''))) });
      }
    }
    for (const e of config.removeElements || []) c.removeElements.add(nameKey(e, HTML_NS));
    for (const e of config.replaceWithChildrenElements || []) c.replaceWithChildrenElements.add(nameKey(e, HTML_NS));
    if (config.attributes) c.attributes = new Set(config.attributes.map((a) => nameKey(a, '')));
    for (const a of config.removeAttributes || []) c.removeAttributes.add(nameKey(a, ''));
    if (config.comments !== undefined) c.comments = !!config.comments;
    if (config.dataAttributes !== undefined) c.dataAttributes = !!config.dataAttributes;
    return c;
  }
  class Sanitizer {
    constructor(config = 'default') {
      sanitizerConfigs.set(this, normalizeConfig(config === 'default' ? null : config));
    }
    get() {
      const c = sanitizerConfigs.get(this);
      const names = (set) => [...set].map((k) => { const [namespace, name] = k.split(' '); return { name, namespace: namespace || null }; });
      const out = { removeElements: names(c.removeElements), replaceWithChildrenElements: names(c.replaceWithChildrenElements),
        removeAttributes: names(c.removeAttributes), comments: c.comments, dataAttributes: c.dataAttributes };
      if (c.elements) out.elements = names(c.elements);
      if (c.attributes) out.attributes = names(c.attributes);
      return out;
    }
    allowElement(e) { const c = sanitizerConfigs.get(this); const k = nameKey(e, HTML_NS); c.removeElements.delete(k); c.replaceWithChildrenElements.delete(k); if (c.elements) c.elements.add(k); return true; }
    removeElement(e) { const c = sanitizerConfigs.get(this); const k = nameKey(e, HTML_NS); if (c.elements) c.elements.delete(k); c.removeElements.add(k); return true; }
    replaceElementWithChildren(e) { const c = sanitizerConfigs.get(this); const k = nameKey(e, HTML_NS); c.replaceWithChildrenElements.add(k); return true; }
    allowAttribute(a) { const c = sanitizerConfigs.get(this); const k = nameKey(a, ''); c.removeAttributes.delete(k); if (c.attributes) c.attributes.add(k); return true; }
    removeAttribute(a) { const c = sanitizerConfigs.get(this); const k = nameKey(a, ''); if (c.attributes) c.attributes.delete(k); c.removeAttributes.add(k); return true; }
    setComments(allow) { sanitizerConfigs.get(this).comments = !!allow; return true; }
    setDataAttributes(allow) { sanitizerConfigs.get(this).dataAttributes = !!allow; return true; }
    removeUnsafe() {
      const c = sanitizerConfigs.get(this);
      for (const k of UNSAFE_ELEMENTS) { if (c.elements) c.elements.delete(k); c.removeElements.add(k); }
      return true;
    }
  }
  function elementKey(id) { return (N.string(id, 2) || '') + ' ' + N.string(id, 0); }
  // Sanitizes a fragment in place: the configuration's rules, then (safe) what is never allowed.
  function sanitizeTree(root, config, safe) {
    const c = normalizeConfig(config);
    const walk = (parent) => {
      let node = N.first(parent);
      while (node) {
        const next = N.next(node);
        const k = N.kind(node);
        if (k === 8) { if (!c.comments) N.remove(node); node = next; continue; }
        if (k === 7) { N.remove(node); node = next; continue; }
        if (k !== 1) { node = next; continue; }
        const key = elementKey(node);
        if ((safe && UNSAFE_ELEMENTS.has(key)) || c.removeElements.has(key)) { N.remove(node); node = next; continue; }
        if (c.replaceWithChildrenElements.has(key) || (c.elements && !c.elements.has(key))) {
          walk(node);
          const kids = childIds(node);
          if (c.elements && !c.elements.has(key) && !c.replaceWithChildrenElements.has(key)) {
            N.remove(node);
          } else {
            for (const kid of kids) N.insert(parent, kid, node);
            N.remove(node);
          }
          node = next;
          continue;
        }
        const per = c.elementAttributes.get(key);
        for (let i = N.attrCount(node) - 1; i >= 0; i--) {
          const ns = N.attrAt(node, i, 0);
          const local = N.attrAt(node, i, 2);
          const ak = (ns || '') + ' ' + local;
          const value = N.attrAt(node, i, 3);
          let drop = c.removeAttributes.has(ak) || (per && per.removeAttributes.has(ak));
          if (!drop && c.attributes && !c.attributes.has(ak) && !(per && per.attributes && per.attributes.has(ak)) && !(c.dataAttributes && !ns && local.startsWith('data-'))) drop = true;
          if (!drop && !c.dataAttributes && !ns && local.startsWith('data-')) drop = true;
          if (safe && !drop) {
            if (!ns && local.startsWith('on')) drop = true;
            else if (URL_ATTRIBUTES.has(N.attrAt(node, i, 4)) && /^\s*(javascript|vbscript|data):/i.test(value) && !(local === 'src' && /^\s*data:image\//i.test(value))) drop = true;
          }
          if (drop) {
            if (ns) N.removeAttrNS(node, ns, local);
            else N.removeAttr(node, N.attrAt(node, i, 4));
          }
        }
        const content = N.templateContent(node);
        if (content) walk(content);
        walk(node);
        node = next;
      }
    };
    walk(root);
  }
  // A fragment for insertion: parsed in context, sanitized when asked (always for the safe methods), its scripts able
  // to run only for an Unsafe method with runScripts.
  function fragmentFor(context, html, options, safe) {
    options = options || {};
    const owner = N.owner(context) || currentDocumentId();
    const fragment = N.parseFragment(context, owner, String(html));
    if (safe || options.sanitizer !== undefined) sanitizeTree(fragment, options.sanitizer === 'default' ? null : options.sanitizer, safe);
    if (safe || !options.runScripts) for (const s of N.elements(fragment, 1, 'script')) alreadyStarted.add(s);
    return fragment;
  }
  function contextFor(parent, doc) {
    if (parent && N.kind(parent) === 1 && !(isHtmlDocument(doc) && isHtml(parent, 'html'))) return parent;
    if (parent && shadowRoots.has(parent)) return shadowRoots.get(parent).host;
    return N.createElement(doc, HTML_NS, 'body');
  }
  const docOfNode = (id) => (N.kind(id) === 9 ? id : N.owner(id));
  function defineInsertion(cls, kinds) {
    for (const safe of [true, false]) {
      const suffix = safe ? '' : 'Unsafe';
      if (kinds.includes('set')) define(cls.prototype, {
        ['setHTML' + suffix](html, options) {
          const id = this[ID];
          if (safe && isHtml(id, 'script')) return;
          const context = shadowRoots.has(id) ? shadowRoots.get(id).host : contextFor(N.templateContent(id) ? id : N.kind(id) === 1 ? id : 0, docOfNode(id));
          const target = N.templateContent(id) || id;
          replaceAll(fragmentFor(context, html, options, safe), target);
        },
      });
      if (kinds.includes('parent')) define(cls.prototype, {
        ['appendHTML' + suffix](html, options) {
          const id = this[ID];
          if (safe && isHtml(id, 'script')) return;
          if (N.kind(id) === 1 && isHtml(id, 'html') && N.parent(id) && N.kind(N.parent(id)) === 9) throw fail('HierarchyRequestError', 'The html element takes no markup.');
          const target = N.templateContent(id) || id;
          preInsert(fragmentFor(contextFor(N.kind(target) === 11 ? (shadowRoots.has(target) ? target : 0) : target, docOfNode(id)), html, options, safe), target, 0);
        },
        ['prependHTML' + suffix](html, options) {
          const id = this[ID];
          if (safe && isHtml(id, 'script')) return;
          if (N.kind(id) === 1 && isHtml(id, 'html') && N.parent(id) && N.kind(N.parent(id)) === 9) throw fail('HierarchyRequestError', 'The html element takes no markup.');
          const target = N.templateContent(id) || id;
          preInsert(fragmentFor(contextFor(N.kind(target) === 11 ? (shadowRoots.has(target) ? target : 0) : target, docOfNode(id)), html, options, safe), target, N.first(target));
        },
      });
      if (kinds.includes('child')) define(cls.prototype, {
        ['beforeHTML' + suffix](html, options) {
          const id = this[ID];
          const parent = N.parent(id);
          if (!parent) return;
          if (N.kind(parent) === 9) throw fail('HierarchyRequestError', 'Markup cannot go beside the document element.');
          preInsert(fragmentFor(contextFor(parent, docOfNode(id)), html, options, safe), parent, id);
        },
        ['afterHTML' + suffix](html, options) {
          const id = this[ID];
          const parent = N.parent(id);
          if (!parent) return;
          if (N.kind(parent) === 9) throw fail('HierarchyRequestError', 'Markup cannot go beside the document element.');
          preInsert(fragmentFor(contextFor(parent, docOfNode(id)), html, options, safe), parent, N.next(id));
        },
        ['replaceWithHTML' + suffix](html, options) {
          const id = this[ID];
          const parent = N.parent(id);
          if (!parent) return;
          if (N.kind(parent) === 9) throw fail('HierarchyRequestError', 'Markup cannot replace the document element.');
          replaceChildId(id, fragmentFor(contextFor(parent, docOfNode(id)), html, options, safe), parent);
        },
      });
    }
  }
  defineInsertion(Element, ['set', 'parent', 'child']);
  defineInsertion(ShadowRoot, ['set', 'parent']);
  defineInsertion(DocumentFragment, ['parent']);
  defineInsertion(CharacterData, ['child']);
  defineInsertion(DocumentType, ['child']);
  // Document.parseHTML(html, options) and parseHTMLUnsafe: a new HTML document.
  for (const safe of [true, false]) {
    Document['parseHTML' + (safe ? '' : 'Unsafe')] = function (html, options) {
      const doc = newDocument('html', 'text/html', documentURL(currentDocumentId()));
      N.parseDocument(doc, String(html));
      for (const s of N.elements(doc, 1, 'script')) alreadyStarted.add(s);
      if (safe || (options && options.sanitizer !== undefined)) {
        const html = documentElementOf(doc);
        if (html) sanitizeTree(html, options && options.sanitizer, safe);
      }
      return wrap(doc);
    };
  }
  // ShadowRoot's and Element's older forms keep their meaning.
  define(ShadowRoot.prototype, { getHTML() { return serializeChildren(this[ID]); } });
