// Prints the vtable slot of each wanted method of WebView2.h's C interfaces, and the IIDs, as Rust constants.
import { readFileSync } from 'node:fs';
const text = readFileSync(process.argv[2], 'utf8');
const wanted = JSON.parse(readFileSync(process.argv[3], 'utf8'));
const out = [];
for (const [iface, methods] of Object.entries(wanted)) {
  const start = text.indexOf(`typedef struct ${iface}Vtbl\n`) >= 0 ? text.indexOf(`typedef struct ${iface}Vtbl\n`) : text.indexOf(`typedef struct ${iface}Vtbl\r\n`);
  if (start < 0) throw new Error('no vtbl ' + iface);
  const end = text.indexOf(`} ${iface}Vtbl;`, start);
  const body = text.slice(start, end);
  const names = [...body.matchAll(/STDMETHODCALLTYPE \*(\w+) \)/g)].map((m) => m[1]);
  const iid = text.match(new RegExp(`const IID IID_${iface} = \\{(0x\\w+),(0x\\w+),(0x\\w+),\\{([^}]*)\\}\\}`));
  if (!iid) throw new Error('no iid ' + iface);
  out.push(`pub const IID_${snake(iface)}: Guid = Guid(${iid[1]}, ${iid[2]}, ${iid[3]}, [${iid[4]}]);`);
  for (const m of methods) {
    const i = names.indexOf(m);
    if (i < 0) throw new Error(`no ${iface}.${m}`);
    out.push(`pub const ${snake(iface)}_${snake(m)}: usize = ${i};`);
  }
}
console.log(out.join('\n'));
function snake(s) {
  return s.replace(/^ICoreWebView2/, 'WV').replace(/([a-z0-9])([A-Z])/g, '$1_$2').replace(/__/g, '_').toUpperCase();
}
