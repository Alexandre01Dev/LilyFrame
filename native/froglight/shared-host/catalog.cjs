// Run on a trusted, finished (and for public distribution, signed) SDK.
// The launcher never consumes a catalog from a site or an app.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const [sdk, out] = process.argv.slice(2);
const version = fs.readFileSync(path.join(sdk, 'runtime.version'), 'utf8').replace(/\r?\n$/, '');
const fields = version.split('.');
if (fields.length !== 3 || !fields.every(f => /^(0|[1-9][0-9]{0,4})$/.test(f) && Number(f) <= 65535))
    throw Error('Bad runtime.version');
const names = ['froglight-lite.exe', 'froglight.exe', 'Engine.dll', 'lilyframe_jsbridge.dll'];
const rows = names.map(name => {
    const data = fs.readFileSync(path.join(sdk, name));
    if (data.length < 512 || data.length > 256*1024*1024 || data.toString('ascii', 0, 2) !== 'MZ')
        throw Error('Expected a Windows executable image for ' + name);
    const bytes = crypto.createHash('sha256').update(data).digest('hex').match(/../g);
    return '    { L"' + name + '", ' + data.length + ', {0x' + bytes.join(',0x') + '} },';
});
fs.writeFileSync(out, '#pragma once\nstruct Part { const wchar_t* name; DWORD bytes; const unsigned char digest[32]; };\n' +
    'inline constexpr wchar_t releaseVersion[]=L"' + version + '";\n' +
    'inline constexpr Part parts[] = {\n' + rows.join('\n') + '\n};\n');
