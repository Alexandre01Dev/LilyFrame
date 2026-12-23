// The realm of what the page reaches first in a template of an iframe's document: the iframe's. The same script in Chromium
// gives what the test expects.
(() => {
  const f = document.createElement('iframe'); document.body.append(f);
  const cw = f.contentWindow, doc = cw.document, said = []; void cw.Function;
  doc.body.innerHTML = '<template><p></p></template><template></template>';
  const [t, other] = doc.querySelectorAll('template');
  const get = (what, from, node) => Object.getOwnPropertyDescriptor(from.prototype, what).get.call(node);
  const is = (what, node, name) => said.push(`${what}: ${node instanceof cw[name]} ${node instanceof window[name]}`);
  const content = get('content', HTMLTemplateElement, t);
  is('content', content, 'DocumentFragment');
  is('document', get('ownerDocument', Node, content), 'HTMLDocument');
  is('child', get('firstChild', Node, content), 'HTMLParagraphElement');
  is('its reading', t.content, 'DocumentFragment');
  is('the other', other.content.ownerDocument, 'HTMLDocument');
  is('made in it', other.content.ownerDocument.createElement('p'), 'HTMLParagraphElement');
  said.push(`one: ${t.content === content} ${other.content.ownerDocument === content.ownerDocument} ${content.ownerDocument.defaultView} ${content.ownerDocument.contentType} ${content.ownerDocument.URL} ${content.ownerDocument.baseURI}`);
  const mine = document.createElement('template');
  is('the page\'s', mine.content.ownerDocument, 'HTMLDocument');
  said.push(`apart: ${mine.content.ownerDocument !== content.ownerDocument}`);
  mine.content.append(t.content.firstChild);
  is('moved to the page\'s', mine.content.firstChild, 'HTMLParagraphElement');
  said.push(`its document: ${mine.content.firstChild.ownerDocument === mine.content.ownerDocument}`);
  return said.join('\n');
})()
