// Every "Froglet" of a page opens Froglet's site, and every "Alexandre Taillet" the page of its author there. The words stay as they are written in each
// section: this finds them once they are on the page, and again when a section comes later or changes its text.
// What is already a link or a button, code, and what a Froglet program draws (its classes begin with lf-) are left alone.
const SITE = 'https://froglet.run/', WORD = /Alexandre Taillet|Froglet/g, LEFT = 'a,button,label,code,pre,svg,script,style,textarea,select,[role=radio],[role=button],[contenteditable],[class^="lf-"],[class*=" lf-"]'

// (a line under the word says that it opens something; its colour stays the one of the sentence)
const FACE = 'a.known{color:inherit;text-decoration:underline;text-decoration-color:#F78BB6b3;text-decoration-thickness:.07em;text-underline-offset:.2em}a.known:hover{text-decoration-color:#FFA3C6}a.known:focus-visible{outline:3px solid #FFCF5C;outline-offset:3px;border-radius:4px}'

export function names(lang) {
  document.head.append(Object.assign(document.createElement('style'), { textContent: FACE }))
  const to = { Froglet: `${SITE}${lang}/`, 'Alexandre Taillet': `${SITE}${lang}/author.html` }
  const tie = text => {                                                            // the text cut around the names it holds
    const parts = document.createDocumentFragment(); let from = 0
    for (const m of text.data.matchAll(WORD)) { parts.append(text.data.slice(from, m.index), Object.assign(document.createElement('a'), { className: 'known', href: to[m[0]], textContent: m[0] })); from = m.index + m[0].length }
    if (from) { parts.append(text.data.slice(from)); text.replaceWith(parts) }
  }
  const look = root => {
    if (root.nodeType === 3) { if (root.data.search(WORD) >= 0 && root.parentElement && !root.parentElement.closest(LEFT)) tie(root); return }
    if (root.nodeType !== 1 || root.closest(LEFT) || root.textContent.search(WORD) < 0) return
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, n => n.data.search(WORD) >= 0 && !n.parentElement.closest(LEFT) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP), found = []
    while (walk.nextNode()) found.push(walk.currentNode); found.forEach(tie)
  }
  look(document.body)
  new MutationObserver(all => { for (const m of all) for (const n of m.addedNodes) if (n.isConnected) look(n) }).observe(document.body, { childList: true, subtree: true })
}
