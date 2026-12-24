// The folder of a lesson as one .zip file, made in the page at the click ("What you have now"). The files are stored as they are.
const TABLE = Uint32Array.from({ length: 256 }, (_, n) => {
    for (let bit = 0; bit < 8; bit++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
    return n;
});
const sum = (bytes) => {
    let crc = -1;
    for (const byte of bytes) crc = TABLE[(crc ^ byte) & 255] ^ (crc >>> 8);
    return (crc ^ -1) >>> 0;
};
/** Numbers one after the other, [value, how many bytes], the smallest byte first. */
const numbers = (...all) => Uint8Array.from(all.flatMap(([value, size]) => Array.from({ length: size }, (_, at) => Math.floor(value / 256 ** at) & 255)));

/** A .zip file of [[name, bytes]]. */
export function zip(files, now = new Date()) {
    const time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
    const day = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
    const parts = [], list = [];
    let at = 0;
    for (const [name, bytes] of files) {
        const letters = new TextEncoder().encode(name);
        // Version 2.0, names in UTF-8, stored; the day, the sum, the size twice, the length of the name.
        const about = [[20, 2], [0x800, 2], [0, 2], [time, 2], [day, 2], [sum(bytes), 4], [bytes.length, 4], [bytes.length, 4], [letters.length, 2], [0, 2]];
        parts.push(numbers([0x04034b50, 4], ...about), letters, bytes);
        list.push(numbers([0x02014b50, 4], [20, 2], ...about, [0, 2], [0, 2], [0, 2], [0, 4], [at, 4]), letters);
        at += 30 + letters.length + bytes.length;
    }
    const size = list.reduce((all, one) => all + one.length, 0);
    return new Blob([...parts, ...list, numbers([0x06054b50, 4], [0, 2], [0, 2], [files.length, 2], [files.length, 2], [size, 4], [at, 4], [0, 2])], { type: "application/zip" });
}

export function take(block) {
    const folder = block.dataset.folder, text = new TextEncoder();
    const files = [...block.querySelectorAll("li")].map((line) => {
        if (line.dataset.base64 !== undefined) return [`${folder}/${line.dataset.name}`, Uint8Array.from(atob(line.dataset.base64), (letter) => letter.charCodeAt(0))];
        const pre = line.querySelector("pre[data-file]");
        return [`${folder}/${pre.dataset.file}`, text.encode(pre.querySelector("code").textContent)];
    });
    const link = Object.assign(document.createElement("a"), { href: URL.createObjectURL(zip(files)), download: `${folder.split("/").at(-1)}.zip` });
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 10000);
}
