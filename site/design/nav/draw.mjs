// Writes drawings.fletx: the pages of the site and their small drawings, from site/nav/pages.js and pictures.js, so that the bar in Froglet and the bar
// in JavaScript never tell two stories. Only the pages that are ready are written: node site/design/nav/draw.mjs after a change there, then compile.
import { writeFileSync } from 'node:fs'
globalThis.location = { search: '' }
const { PAGES, GROUPS, BAR, BESIDE, ready } = await import('../../nav/pages.js'), { PICTURES } = await import('../../nav/pictures.js')
const ids = Object.keys(PAGES).filter(ready), q = s => JSON.stringify(s), Name = id => 'Draw' + id[0].toUpperCase() + id.slice(1)
writeFileSync(new URL('drawings.fletx', import.meta.url), `include std.dom;
import kit.{tr};

// Written by draw.mjs, from site/nav/pages.js and pictures.js: change those, then run it again.

/// A page of the site: its place in it, the group of the bar that holds it ("" for none), the one it goes with although the bar names it alone, whether it stands beside the site.
/// ask: what its address says after the language. of: the page whose bar names it (its documentation).
export record Page { id: String, url: String, group: String, near: String, beside: Bool, ask: String, of: String }
export fun allPages(): List<Page> { return PAGES; }
const PAGES: List<Page> = [
${ids.map(id => `    Page(id: ${q(id)}, url: ${q(PAGES[id].url)}, group: ${q(PAGES[id].group ?? '')}, near: ${q(PAGES[id].near ?? '')}, beside: ${!!PAGES[id].beside}, ask: ${q(PAGES[id].ask ?? '')}, of: ${q(PAGES[id].of ?? '')})`).join(',\n')}
];
/// The bar from left to right: a group opens its pages, a page is a link.
export fun inBar(): List<String> { return BAR; }
const BAR: List<String> = [${BAR.filter(b => GROUPS[b] || ready(b)).map(q).join(', ')}];
export fun groupName(id: String): String { return ${Object.keys(GROUPS).map(g => `if (id == ${q(g)}) tr(fr: ${q(GROUPS[g].fr)}, en: ${q(GROUPS[g].en)}) else `).join('')}""; }
export fun pageName(id: String): String {
${ids.map(id => `    if (id == ${q(id)}) { return tr(fr: ${q(PAGES[id].fr[0])}, en: ${q(PAGES[id].en[0])}); }`).join('\n')}
    return "";
}
/// Its name aloud, when it is not the one that is written.
export fun saidName(id: String, all: Bool): String? {
${ids.filter(id => PAGES[id].said).map(id => `    if (id == ${q(id)}) { return ${q(PAGES[id].said)} + (if (all) ". " + pageLine(id) else ""); }`).join('\n')}
    return null;
}
/// Its name where nothing else says whose it is.
export fun fullName(id: String): String {
${ids.filter(id => PAGES[id].fr[2]).map(id => `    if (id == ${q(id)}) { return tr(fr: ${q(PAGES[id].fr[2])}, en: ${q(PAGES[id].en[2])}); }`).join('\n')}
    return pageName(id);
}
export fun pageLine(id: String): String {
${ids.map(id => `    if (id == ${q(id)}) { return tr(fr: ${q(PAGES[id].fr[1])}, en: ${q(PAGES[id].en[1])}); }`).join('\n')}
    return "";
}

${ids.map(id => `fun ${Name(id)}(): Node { return ${PICTURES[id]}; }`).join('\n')}
export fun Drawing(id: String): Node {
${ids.slice(1).map(id => `    if (id == ${q(id)}) { return <${Name(id)}/>; }`).join('\n')}
    return <${Name(ids[0])}/>;
}
`)
console.log(ids.join(' '))
