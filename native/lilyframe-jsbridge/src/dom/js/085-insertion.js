  // ---- HTML's parsing methods (setHTML, the positional *HTML methods and their Unsafe forms, Document.parseHTML) and
  // the Sanitizer they use: its configuration, and what the safe methods always remove. ----

  const UNSAFE_ELEMENTS = new Set([HTML_NS + ' script', SVG_NS + ' script', HTML_NS + ' frame', HTML_NS + ' iframe', HTML_NS + ' object',
    HTML_NS + ' embed', SVG_NS + ' use', HTML_NS + ' frameset', HTML_NS + ' noscript', HTML_NS + ' noembed', HTML_NS + ' noframes',
    HTML_NS + ' template', HTML_NS + ' base', HTML_NS + ' meta', HTML_NS + ' link', HTML_NS + ' style', SVG_NS + ' style']);
  // What "remove unsafe" takes out of an explicit configuration (the default one removes all of UNSAFE_ELEMENTS).
  const REMOVE_UNSAFE = new Set([HTML_NS + ' script', SVG_NS + ' script', HTML_NS + ' frame', HTML_NS + ' iframe', HTML_NS + ' object',
    HTML_NS + ' embed', SVG_NS + ' use']);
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
    // Already normalized (the streaming parse sanitizes node by node with one).
    if (config.removeElements instanceof Set && config.elementAttributes instanceof Map) return config;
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
  function copyConfig(c) {
    return { ...c, elements: c.elements && new Set(c.elements), removeElements: new Set(c.removeElements),
      replaceWithChildrenElements: new Set(c.replaceWithChildrenElements), attributes: c.attributes && new Set(c.attributes),
      removeAttributes: new Set(c.removeAttributes), elementAttributes: new Map(c.elementAttributes), explicit: c.explicit };
  }
  class Sanitizer {
    constructor(config = 'default') {
      const c = normalizeConfig(config === 'default' ? null : config);
      sanitizerConfigs.set(this, c);
      c.explicit = config !== 'default';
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
    const explicit = config instanceof Sanitizer || (config && config.removeElements instanceof Set) ? !!c.explicit : !!config;
    const unsafe = explicit ? REMOVE_UNSAFE : UNSAFE_ELEMENTS;
    const walk = (parent) => {
      let node = N.first(parent);
      while (node) {
        const next = N.next(node);
        const k = N.kind(node);
        if (k === 8) { if (!c.comments) N.remove(node); node = next; continue; }
        if (k === 7) { N.remove(node); node = next; continue; }
        if (k !== 1) { node = next; continue; }
        const key = elementKey(node);
        if ((safe && unsafe.has(key)) || c.removeElements.has(key)) { N.remove(node); node = next; continue; }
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
          // Without a global attribute list, an element's own list is what it may keep.
          if (!drop && !c.attributes && per && per.attributes && !per.attributes.has(ak) && !(c.dataAttributes && !ns && local.startsWith('data-'))) drop = true;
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
    const owner = markupOwner(context);
    const fragment = N.parseFragment(context, owner, String(html), noScripting(owner));
    if (safe || options.sanitizer !== undefined) sanitizeTree(fragment, options.sanitizer === 'default' ? null : options.sanitizer, safe);
    if (safe || !options.runScripts) for (const s of N.elements(fragment, 1, 'script')) alreadyStarted.add(s);
    attachDeclarativeShadows(fragment);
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
          if (safe && isScriptElement(id)) return;
          const context = shadowRoots.has(id) ? shadowRoots.get(id).host : N.kind(id) === 1 && isHtml(id, 'html') ? id
            : contextFor(N.templateContent(id) ? id : N.kind(id) === 1 ? id : 0, docOfNode(id));
          const target = N.templateContent(id) || id;
          replaceAll(fragmentFor(context, html, options, safe), target);
        },
      });
      if (kinds.includes('parent')) define(cls.prototype, {
        ['appendHTML' + suffix](html, options) {
          const id = this[ID];
          if (safe && isScriptElement(id)) return;
          if (N.kind(id) === 1 && isHtml(id, 'html')) throw fail('HierarchyRequestError', 'The html element takes no markup.');
          const target = N.templateContent(id) || id;
          const context = N.templateContent(id) ? id : contextFor(N.kind(target) === 11 ? (shadowRoots.has(target) ? target : 0) : target, docOfNode(id));
          preInsert(fragmentFor(context, html, options, safe), target, 0);
        },
        ['prependHTML' + suffix](html, options) {
          const id = this[ID];
          if (safe && isScriptElement(id)) return;
          if (N.kind(id) === 1 && isHtml(id, 'html')) throw fail('HierarchyRequestError', 'The html element takes no markup.');
          const target = N.templateContent(id) || id;
          const context = N.templateContent(id) ? id : contextFor(N.kind(target) === 11 ? (shadowRoots.has(target) ? target : 0) : target, docOfNode(id));
          preInsert(fragmentFor(context, html, options, safe), target, N.first(target));
        },
      });
      if (kinds.includes('child')) define(cls.prototype, {
        ['beforeHTML' + suffix](html, options) {
          const id = this[ID];
          const parent = N.parent(id);
          if (!parent) return;
          if (safe && isScriptElement(parent)) return;
          if ((N.kind(parent) === 11 && !shadowRoots.has(parent) && !N.templateHost(parent)) || (N.kind(parent) === 1 && (isHtml(parent, 'html') || isHtml(parent, 'template'))))
            throw fail('HierarchyRequestError', 'Markup cannot go here.');
          if (N.kind(parent) === 9) throw fail('HierarchyRequestError', 'Markup cannot go beside the document element.');
          preInsert(fragmentFor(streamContext(parent, id), html, options, safe), parent, id);
        },
        ['afterHTML' + suffix](html, options) {
          const id = this[ID];
          const parent = N.parent(id);
          if (!parent) return;
          if (safe && isScriptElement(parent)) return;
          if ((N.kind(parent) === 11 && !shadowRoots.has(parent) && !N.templateHost(parent)) || (N.kind(parent) === 1 && (isHtml(parent, 'html') || isHtml(parent, 'template'))))
            throw fail('HierarchyRequestError', 'Markup cannot go here.');
          if (N.kind(parent) === 9) throw fail('HierarchyRequestError', 'Markup cannot go beside the document element.');
          preInsert(fragmentFor(streamContext(parent, id), html, options, safe), parent, N.next(id));
        },
        ['replaceWithHTML' + suffix](html, options) {
          const id = this[ID];
          const parent = N.parent(id);
          if (!parent) return;
          if (safe && isScriptElement(parent)) return;
          if ((N.kind(parent) === 11 && !shadowRoots.has(parent) && !N.templateHost(parent)) || (N.kind(parent) === 1 && (isHtml(parent, 'html') || isHtml(parent, 'template'))))
            throw fail('HierarchyRequestError', 'Markup cannot go here.');
          if (N.kind(parent) === 9) throw fail('HierarchyRequestError', 'Markup cannot replace the document element.');
          replaceChildId(id, fragmentFor(streamContext(parent, id), html, options, safe), parent);
        },
      });
    }
  }
  defineInsertion(Element, ['set', 'parent', 'child']);
  defineInsertion(ShadowRoot, ['set', 'parent']);
  defineInsertion(CharacterData, ['child']);

  // ---- The streaming HTML methods (streamHTML, streamAppendHTML, streamPrependHTML, streamBeforeHTML,
  // streamAfterHTML, streamReplaceWithHTML and their Unsafe forms): a WritableStream whose chunks (strings) the HTML
  // parser takes as they come, in the context the non-streaming method would use, its nodes going straight into the
  // tree at the insertion point. The parse is native and logs what it changes; the changes are accounted for here
  // (mutation records, ranges, connected steps, the sanitizer), and with runScripts (Unsafe) a script runs where its
  // end tag is, the parse stopping for it. ----
  function validSanitizerOptions(options) {
    const s = options && options.sanitizer;
    if (s && typeof s === 'object' && !(s instanceof Sanitizer)) {
      if (s.elements && s.removeElements) throw new TypeError('A sanitizer configuration cannot have both elements and removeElements.');
      if (s.attributes && s.removeAttributes) throw new TypeError('A sanitizer configuration cannot have both attributes and removeAttributes.');
    }
  }
  // What the sanitizer does to a node the parse just put in: removes it (dropped, with what it will get), or takes off
  // attributes. An element to be replaced by its children is unwrapped when the stream ends.
  function sanitizeStreamed(node, s) {
    const k = N.kind(node);
    if (k === 7) return true;
    if (k === 8) return !s.config.comments;
    if (k !== 1) return false;
    const key = elementKey(node);
    if ((s.safe && (s.config.explicit ? REMOVE_UNSAFE : UNSAFE_ELEMENTS).has(key)) || s.config.removeElements.has(key)) return true;
    if (s.config.replaceWithChildrenElements.has(key)) s.unwrap.push(node);
    else if (s.config.elements && !s.config.elements.has(key)) return true;
    const scratch = N.createFragment(N.owner(node));
    const copy = N.clone(node, 0, N.owner(node));
    N.insert(scratch, copy, 0);
    sanitizeTree(scratch, s.config, s.safe);
    // The attributes the sanitizer kept: the others go.
    const kept = N.first(scratch) ? new Set(Array.from({ length: N.attrCount(copy) }, (_, i) => (N.attrAt(copy, i, 0) || '') + ' ' + N.attrAt(copy, i, 2))) : new Set();
    for (let i = N.attrCount(node) - 1; i >= 0; i--) {
      const ns = N.attrAt(node, i, 0);
      const local = N.attrAt(node, i, 2);
      if (kept.has((ns || '') + ' ' + local)) continue;
      if (ns) N.removeAttrNS(node, ns, local);
      else N.removeAttr(node, N.attrAt(node, i, 4));
    }
    return false;
  }
  function applyStreamLog(log, n, s) {
    for (let i = 0; i < n;) {
      const op = log[i];
      if (op === 1) {
        const node = log[i + 1], parent = log[i + 2], prev = log[i + 3], next = log[i + 4], moved = log[i + 5];
        i += 6;
        if (s.dropped.has(parent) || (s.sanitize && !moved && sanitizeStreamed(node, s))) {
          // Dropped by the sanitizer (or inside what was): out of the tree, unseen.
          s.dropped.add(node);
          N.remove(node);
          continue;
        }
        if (isScriptElement(node)) {
          if (s.runScripts) {
            parserInserted.add(node);
            s.scripts.add(node);
          } else alreadyStarted.add(node);
        }
        if (!moved && N.kind(node) === 1 && isHtml(node, 'img')) updateImageData(node);
        if (!moved && N.kind(node) === 1) { loadStyleImages(node); loadSvgImage(node); }
        if (!moved && N.kind(node) === 1 && isHtml(node, 'style')) {
          streamOpenStyles.add(node);
          s.styles.add(node);
        }
        if (rangesLive()) rangesInserted(parent, node);
        queueChildList(parent, [node], [], prev, next);
        childrenChanged(parent);
        for (const d of moved ? inclusiveDescendantsShadowIncluding(node) : [node]) if (isConnected(d)) connectedSteps(d);
      } else if (op === 2) {
        const node = log[i + 1], parent = log[i + 2], prev = log[i + 3], next = log[i + 4];
        i += 5;
        if (s.dropped.has(node)) continue;
        queueChildList(parent, [], [node], prev, next);
        childrenChanged(parent);
      } else if (op === 5) {
        // A declarative shadow root the parse attached: its mode and flags from its template.
        const host = log[i + 1], root = log[i + 2], template = log[i + 3];
        i += 4;
        shadowRoots.set(root, {
          host, mode: asciiLower(N.getAttr(template, 'shadowrootmode') || 'open'), delegatesFocus: N.getAttr(template, 'shadowrootdelegatesfocus') !== null,
          slotAssignment: 'named', clonable: N.getAttr(template, 'shadowrootclonable') !== null,
          serializable: N.getAttr(template, 'shadowrootserializable') !== null, declarative: true,
        });
        shadowOf.set(host, root);
      } else if (op === 4) {
        const node = log[i + 1];
        i += 2;
        if (streamOpenStyles.delete(node)) {
          s.styles.delete(node);
          characterDataChanged(N.first(node) || node);
        }
      } else if (op === 3) {
        const node = log[i + 1], length = log[i + 2];
        i += 3;
        queueCharacterData(node, N.string(node, 3).slice(0, length));
        characterDataChanged(node);
      } else break;
    }
  }
  // A script whose end tag the parse reached, as HTML's "prepare the script element" sorts it: inline classic now;
  // a classic one with src (not async or defer) blocks the parse until it has run (a task: its fetch); async ones run
  // as tasks; defer ones and modules (not async) when the stream ends. Only connected scripts of the page run.
  function streamedScriptTiming(id) {
    parserInserted.delete(id);
    if (!isConnected(id) || alreadyStarted.has(id) || inDocument(id) !== mainDocument) return null;
    if (!isHtml(id, 'script')) return 'inline';
    const kind = scriptKind(id);
    if (!kind || kind === 'importmap') return null;
    if (kind === 'classic' && N.getAttr(id, 'nomodule') !== null) {
      alreadyStarted.add(id);
      return null;
    }
    const src = N.getAttr(id, 'src') !== null;
    if (kind === 'module') return N.getAttr(id, 'async') !== null ? 'async' : 'defer';
    if (!src) return 'inline';
    if (N.getAttr(id, 'async') !== null) return 'async';
    if (N.getAttr(id, 'defer') !== null) return 'defer';
    return 'blocking';
  }
  // (`nested`: from the page's own call, as runScriptElement's.)
  function executeStreamedScript(id, nested) {
    if (alreadyStarted.has(id)) return;
    alreadyStarted.add(id);
    if (!isHtml(id, 'script')) {
      // An SVG script: its text, as a classic script.
      try { evalScript(N.string(id, 4), importsSay(id, inlineName(id), false), false); } catch (e) { reportException(e); }
      return;
    }
    const module = scriptKind(id) === 'module';
    if (N.getAttr(id, 'src') !== null) {
      if (runScriptElement(id, module, true, nested)) fireLoadOrError(id, 'load');
    } else runScriptElement(id, module, false, nested);
  }
  function streamInto(context, parent, reference, options, safe) {
    options = options || {};
    const doc = N.kind(parent) === 9 ? parent : N.owner(parent);
    const sanitize = safe || options.sanitizer !== undefined;
    const s = {
      runScripts: !safe && !!options.runScripts, safe, sanitize,
      explicit: options.sanitizer instanceof Sanitizer ? !!sanitizerConfigs.get(options.sanitizer).explicit : options.sanitizer !== undefined && options.sanitizer !== 'default',
      config: sanitize ? copyConfig(normalizeConfig(options.sanitizer === 'default' ? null : options.sanitizer)) : null,
      dropped: new Set(), unwrap: [], scripts: new Set(), styles: new Set(),
    };
    if (s.config) s.config.explicit = s.explicit;
    // Declarative shadow roots: unsafe without a sanitizer, or a sanitizer (explicit, for the safe forms) that keeps shadowrootmode.
    const keepsMode = (c) => !c.removeAttributes.has(' shadowrootmode') && (!c.attributes || c.attributes.has(' shadowrootmode'));
    const shadowRootsAllowed = s.config ? (s.explicit || !safe) && keepsMode(s.config) : !safe;
    let handle = N.streamOpen(context, parent, reference || 0, noScripting(doc), s.runScripts ? 1 : 0, shadowRootsAllowed ? 1 : 0);
    if (handle && s.config && s.config.replaceWithChildrenElements.size) {
      const names = [...s.config.replaceWithChildrenElements].filter((k) => k.startsWith(HTML_NS + ' ')).map((k) => k.slice(HTML_NS.length + 1));
      if (names.length) N.streamNoShadowHosts(handle, names.join(' '));
    }
    let controller = null;
    let blocked = false;
    let pending = [];
    let closing = null;
    const deferred = [];
    const end = () => {
      if (!handle) return;
      N.streamFree(handle);
      handle = 0;
      for (const script of s.scripts) {
        if (parserInserted.delete(script)) alreadyStarted.add(script);
      }
      s.scripts.clear();
      // The end pops what is still open: a style element gets its sheet.
      for (const style of s.styles) streamOpenStyles.delete(style);
      s.styles.clear();
      for (const e of s.unwrap) {
        const p = N.parent(e);
        if (!p) continue;
        const kids = childIds(e);
        for (const kid of kids) insertNode(kid, p, e, false);
        removeNode(e, false);
      }
      s.unwrap = [];
    };
    // Parses what the parser has and `chunk` until it wants more, ends, or waits for a parser-blocking script.
    const pump = (chunk, last) => {
      if (!handle) return;
      let out = N.streamWrite(handle, chunk, last ? 1 : 0);
      for (;;) {
        const n = out.length;
        const status = out[n - 2];
        applyStreamLog(out, n - 2, s);
        if (status === 4) {
          // Stopped at the scripts' budget (dombind.c throws first while it lasts): not taken up again, never ended as
          // if the rest had been parsed.
          end();
          deferred.length = 0;
          throw new Error('interrupted: the parse was stopped at the time budget of a script');
        }
        if (status === 2) {
          end();
          deferred.length = 0;
          throw fail('HierarchyRequestError', 'The node the markup was to go before is no longer there.');
        }
        if (status === 1) {
          const script = out[n - 1];
          s.scripts.delete(script);
          const timing = streamedScriptTiming(script);
          if (timing === 'blocking') {
            blocked = true;
            queueTask(() => {
              if (!handle) return;
              executeStreamedScript(script);
              blocked = false;
              resume();
            });
            return;
          }
          if (timing === 'inline') executeStreamedScript(script, true);
          else if (timing === 'async') queueTask(() => { if (handle || isConnected(script)) executeStreamedScript(script); });
          else if (timing === 'defer') deferred.push(script);
          out = N.streamWrite(handle, '', last ? 1 : 0);
          continue;
        }
        if (last || status === 3) {
          end();
          const scripts = deferred.splice(0);
          for (const d of scripts) queueTask(() => { if (isConnected(d)) executeStreamedScript(d); });
        }
        return;
      }
    };
    // After a parser-blocking script: the chunks written meanwhile, and the end if close() came.
    const resume = () => {
      const chunk = pending.join('');
      pending = [];
      try {
        pump(chunk, closing !== null);
      } catch (e) {
        if (closing) closing.reject(e);
        else if (controller) controller.error(e);
        closing = null;
        return;
      }
      if (!blocked && closing) {
        closing.resolve(undefined);
        closing = null;
      }
    };
    return new WritableStream({
      start(c) { controller = c; },
      write(chunk) {
        try {
          const text = typeof chunk === 'string' ? chunk : `${chunk}`;
          if (!handle) return;
          if (reference && N.parent(reference) !== parent) throw fail('HierarchyRequestError', 'The node the markup was to go before is no longer there.');
          if (blocked) {
            pending.push(text);
            return;
          }
          pump(text, false);
        } catch (e) {
          pending = [];
          blocked = false;
          deferred.length = 0;
          end();
          throw e;
        }
      },
      close() {
        if (blocked) {
          closing = Promise.withResolvers ? Promise.withResolvers() : (() => { let resolve, reject; const promise = new Promise((a, b) => { resolve = a; reject = b; }); return { promise, resolve, reject }; })();
          return closing.promise;
        }
        pump('', true);
      },
      abort() {
        pending = [];
        blocked = false;
        deferred.length = 0;
        end();
      },
    });
  }
  const isScriptElement = (id) => N.kind(id) === 1 && (isHtml(id, 'script') || (N.ns(id) === 2 && N.string(id, 0) === 'script'));
  // The parent a positional streaming method streams into: an element (not html, template or script), a shadow root or
  // a template's contents.
  function childStreamParent(id) {
    const parent = N.parent(id);
    if (parent && isScriptElement(parent)) throw fail('NotSupportedError', 'Markup cannot be streamed into a script element.');
    if (!parent || N.kind(parent) === 9 || (N.kind(parent) === 11 && !shadowRoots.has(parent) && !N.templateHost(parent))
      || (N.kind(parent) === 1 && (isHtml(parent, 'html') || isHtml(parent, 'template'))))
      throw fail('HierarchyRequestError', 'The node has no parent element to stream markup into.');
    return parent;
  }
  // The context element for a parse into parent: a template's contents parse in the template.
  const streamContext = (parent, id) => (N.kind(parent) === 11 && N.templateHost(parent) ? N.templateHost(parent) : contextFor(parent, docOfNode(id)));
  function defineStreaming(cls, kinds) {
    for (const safe of [true, false]) {
      const suffix = safe ? '' : 'Unsafe';
      const methods = {};
      if (kinds.includes('set')) methods['streamHTML' + suffix] = function (options) {
        const id = this[ID];
        if (isScriptElement(id)) throw fail('NotSupportedError', 'Markup cannot be streamed into a script element.');
        validSanitizerOptions(options);
        const context = shadowRoots.has(id) ? shadowRoots.get(id).host : N.kind(id) === 1 && isHtml(id, 'html') ? id
          : contextFor(N.templateContent(id) ? id : N.kind(id) === 1 ? id : 0, docOfNode(id));
        const target = N.templateContent(id) || id;
        replaceAll(0, target);
        return streamInto(context, target, 0, options, safe);
      };
      if (kinds.includes('parent')) {
        for (const [name, first] of [['streamAppendHTML', false], ['streamPrependHTML', true]]) {
          methods[name + suffix] = function (options) {
            const id = this[ID];
            if (isScriptElement(id)) throw fail('NotSupportedError', 'Markup cannot be streamed into a script element.');
            if (N.kind(id) === 1 && isHtml(id, 'html')) throw fail('HierarchyRequestError', 'The html element takes no streamed markup at its ends.');
            validSanitizerOptions(options);
            const target = N.templateContent(id) || id;
            const context = contextFor(N.kind(target) === 11 ? (shadowRoots.has(target) ? target : 0) : target, docOfNode(id));
            return streamInto(context, target, first ? N.first(target) : 0, options, safe);
          };
        }
      }
      if (kinds.includes('child')) {
        for (const where of ['Before', 'After', 'ReplaceWith']) {
          methods['stream' + where + 'HTML' + suffix] = function (options) {
            const id = this[ID];
            const parent = childStreamParent(id);
            validSanitizerOptions(options);
            const reference = where === 'Before' ? id : N.next(id);
            const context = streamContext(parent, id);
            if (where === 'ReplaceWith') removeNode(id, false);
            return streamInto(context, parent, reference, options, safe);
          };
        }
      }
      define(cls.prototype, methods);
    }
  }
  defineStreaming(Element, ['set', 'parent', 'child']);
  defineStreaming(ShadowRoot, ['set', 'parent']);
  defineStreaming(CharacterData, ['child']);
  // Document.parseHTML(html, options) and parseHTMLUnsafe: a new HTML document.
  for (const safe of [true, false]) {
    Document['parseHTML' + (safe ? '' : 'Unsafe')] = function (html, options) {
      const doc = newDocument('html', 'text/html', documentURL(currentDocumentId()), true);
      N.parseDocument(doc, String(html), 1);
      for (const s of N.elements(doc, 1, 'script')) alreadyStarted.add(s);
      if (safe || (options && options.sanitizer !== undefined)) {
        const html = documentElementOf(doc);
        if (html) sanitizeTree(html, options && options.sanitizer, safe);
      }
      attachDeclarativeShadows(doc);
      return wrap(doc);
    };
  }
  // ShadowRoot's and Element's older forms keep their meaning.
  define(ShadowRoot.prototype, { getHTML() { return serializeChildren(this[ID]); } });
