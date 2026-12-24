// What a page of no origin (an iframe's sandbox without allow-same-origin) may read back of the images it draws, and says of
// itself, run inside it: a srcdoc one whose `<base>` names another site, and one with an address of its maker's site. `site`
// and `other`: the two sites; Chromium gives what the test expects.
(async (site, other) => {
  const log = [], short = (url) => String(url).replaceAll(other, 'other').replaceAll(site, 'site').replace(/[0-9a-f]{8}-[0-9a-f-]{27}/, 'id');
  const back = (src) => new Promise((r) => {
    const i = new Image(); i.onload = i.onerror = () => {
      const c = document.createElement('canvas'), x = c.getContext('2d'); x.fillRect(0, 0, 1, 1); x.drawImage(i, 0, 0);
      const out = []; for (const f of [() => c.toDataURL(), () => x.getImageData(0, 0, 1, 1)]) try { f(); out.push('read'); } catch (e) { out.push(e.name); }
      r([...new Set(out)].join());
    }; i.src = src; });
  const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==';
  const blob = URL.createObjectURL(new Blob([Uint8Array.from(atob(png), (c) => c.charCodeAt(0))], { type: 'image/png' }));
  for (const [name, src] of [['other', other + '/a.png'], ['a.png', 'a.png'], ['site', site + '/b.png'], ['data', 'data:image/png;base64,' + png], ['blob', blob]]) log.push(`${name}: ${await back(src)}`);
  log.push(short(blob));
  onmessage = (e) => log.push(`${e.data} from ${short(e.origin)}`);
  postMessage('to site', site); postMessage('to any', '*'); await new Promise((r) => setTimeout(r, 60));
  return log.join(' | ');
})
