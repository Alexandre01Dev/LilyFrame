// `document.fonts`. The engine has the page's own fonts for the page; what a script writes in a canvas is drawn by the worker's browser,
// which is told of them here, once a script draws or asks for them.
import { declarations } from './style.js';

const own = globalThis.fonts;                                 // the worker's own set of fonts

export class Fonts {
  constructor(doc) { Object.assign(this, { $doc: doc, status: 'loading' }); }
  /** The faces that its style sheets name. */
  $come() { return (this.$coming ||= Promise.allSettled(this.$doc.querySelectorAll('style, link').map(one => named(one)))); }
  /** Those the page's letters need are there. */
  get ready() {
    return (this.$ready ||= this.$come().then(async () => {
      const text = this.$doc.body.textContent;
      await Promise.allSettled([...own || []].map(({ style, weight, family }) => own.load(`${style} ${weight.split(' ')[0]} 16px "${plain(family)}"`, text)));
      this.status = 'loaded';
      return this;
    }));
  }
  async load(...given) {
    await this.$come();
    return own ? own.load(...given) : [];
  }
  check(...given) { return !own || own.check(...given); }
  add(face) { own?.add(face); return this; }
  addEventListener(...given) { own?.addEventListener(...given); }
  removeEventListener(...given) { own?.removeEventListener(...given); }
}

const plain = family => family.replace(/^["']|["']$/g, '');
async function named(sheet) {
  if (sheet.localName === 'link' && !sheet.relList.contains('stylesheet')) return;
  const from = sheet.href || sheet.baseURI, css = sheet.href ? await (await fetch(sheet.href)).text() : sheet.textContent;
  for (const [, inside] of css.matchAll(/@font-face\s*\{([^}]*)\}/gi)) {
    const said = declarations(inside), value = name => said.get(name)?.value;
    const source = value('src').replace(/url\(\s*["']?([^"')]+)["']?\s*\)/g, (_, address) => `url("${new URL(address, from).href}")`);
    own?.add(new FontFace(plain(value('font-family')), source, { style: value('font-style'), weight: value('font-weight'), stretch: value('font-stretch'), unicodeRange: value('unicode-range') }));
  }
}
