({
  parts() {
    const log = [], wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
    const good = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==';
    const shown = async (src) => { const i = document.createElement('img'); i.onload = i.onerror = (e) => log.push(`${e.type} ${i.naturalWidth}x${i.naturalHeight}`); document.body.append(i); i.src = src; await wait(); };
    return { log, wait, good, shown };
  },
  cases: {
    async a_picture({ good, shown }) { for (const s of ['', '#1', '#', '#a%20b,c', '%23']) await shown(good + s); },
    async a_drawing({ shown }) { const svg = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='5' height='4'/%3E"; for (const s of ['', '#name']) await shown(svg + s); await shown('data:image/svg+xml;base64,' + btoa("<svg xmlns='http://www.w3.org/2000/svg' width='5' height='4'/>") + '#name'); },
    async fetched({ log }) { for (const s of ['data:text/plain,a#b', 'data:text/plain,a%23b', 'data:text/plain;base64,YWI=#c', 'data:text/plain,#a']) log.push(await (await fetch(s)).text()); },
    async a_script({ log, wait }) { globalThis.heard = (x) => log.push(x); for (const s of ['data:text/javascript,heard(1)#2', 'data:text/javascript;base64,' + btoa('heard(3)') + '#4']) { const e = document.createElement('script'); e.src = s; e.onerror = () => log.push('error'); document.head.append(e); await wait(); } },
  },
})
