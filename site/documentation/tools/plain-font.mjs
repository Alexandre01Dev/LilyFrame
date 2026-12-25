// Takes the joined signs out of a font for code: a reader must see "<=" and "=>" as the two signs they type.
//
//   node Site/tools/plain-font.mjs Site/shell/fonts/jetbrains-mono-*.woff2
//
// It writes each file again without its table GSUB, which is what draws two signs as one (and a third of the file). The CSS
// says it too (web/site.css, for a font of the reader's own), but only of what is marked as code. To run again when the font
// is brought up to date; a file that has no such table is left as it is.
import fs from "node:fs";
import zlib from "node:zlib";

// The names a WOFF2 file writes as a number, in the order of its specification.
const NAMES = ("cmap head hhea hmtx maxp name OS/2 post cvt_ fpgm glyf loca prep CFF_ VORG EBDT EBLC gasp hdmx kern LTSH PCLT VDMX vhea vmtx BASE GDEF GPOS GSUB "
    + "EBSC JSTF MATH CBDT CBLC COLR CPAL SVG_ sbix acnt avar bdat bloc bsln cvar fdsc feat fmtx fvar gvar hsty just lcar mort morx opbd prop trak Zapf Silf Glat Gloc Feat Sill").split(" ");
const HEAD = 48;

export function withoutJoinedSigns(font) {
    if (font.toString("latin1", 0, 4) !== "wOF2" || font.readUInt32BE(28) || font.readUInt32BE(40)) throw new Error("a WOFF2 file without notes of its own is expected");
    let at = HEAD;
    const number = () => { for (let value = 0; ;) { const byte = font[at++]; value = value * 128 + (byte & 127); if (byte < 128) return value; } };
    const tables = Array.from({ length: font.readUInt16BE(12) }, () => {
        const from = at, flags = font[at++], other = (flags & 63) === 63;
        const name = other ? font.toString("latin1", at, (at += 4)) : NAMES[flags & 63];
        const size = number(), changed = /^(glyf|loca)$/.test(name) ? flags >> 6 !== 3 : flags >> 6 !== 0;
        return { name, size, length: changed ? number() : size, entry: font.subarray(from, at) };
    });
    const data = zlib.brotliDecompressSync(font.subarray(at, at + font.readUInt32BE(20)));
    let start = 0;
    for (const table of tables) table.data = data.subarray(start, (start += table.length));
    const kept = tables.filter(({ name }) => name !== "GSUB");
    if (kept.length === tables.length) return font;
    const packed = zlib.brotliCompressSync(Buffer.concat(kept.map((table) => table.data)), { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_MODE]: zlib.constants.BROTLI_MODE_FONT } });
    const head = Buffer.from(font.subarray(0, HEAD));
    const body = Buffer.concat([head, ...kept.map((table) => table.entry), packed]), whole = Buffer.concat([body, Buffer.alloc((4 - body.length % 4) % 4)]);
    whole.writeUInt32BE(whole.length, 8);
    whole.writeUInt16BE(kept.length, 12);
    whole.writeUInt32BE(12 + kept.reduce((sum, { size }) => sum + 16 + Math.ceil(size / 4) * 4, 0), 16);
    whole.writeUInt32BE(packed.length, 20);
    return whole;
}

for (const file of process.argv.slice(2)) {
    const before = fs.readFileSync(file), after = withoutJoinedSigns(before);
    if (after !== before) fs.writeFileSync(file, after);
    console.log(`${file}: ${before.length} bytes, ${after === before ? "nothing to take out" : `${after.length} now`}`);
}
