// print.js: the picture of a window, painted again from its own elements: what the water gives back. After home/pond/print.js, for the
// foot of a window only. Words are bars: the waves would blur them anyway.

/** Paints the lowest `tall` pixels of `element` on `canvas`, `k` dots for a pixel. The element may be the body of a page in a frame. */
export function print(element, canvas, k, tall) {
    const style = element.ownerDocument.defaultView.getComputedStyle.bind(element.ownerDocument.defaultView);
    const whole = element.getBoundingClientRect(), high = Math.min(tall, whole.height), top = whole.bottom - high;
    canvas.width = Math.max(1, Math.round(whole.width * k));
    canvas.height = Math.max(1, Math.round(high * k));
    const x = canvas.getContext("2d");
    x.setTransform(k, 0, 0, k, -whole.left * k, -top * k);

    const corners = (st, w, h) => ["TopLeft", "TopRight", "BottomRight", "BottomLeft"].map((c) => Math.min(parseFloat(st[`border${c}Radius`]) || 0, w / 2, h / 2));
    const walk = (node) => {
        if (node.nodeType === 3) {
            if (!node.data.trim()) return;
            const range = node.ownerDocument.createRange();
            range.selectNodeContents(node);
            x.fillStyle = style(node.parentElement).color;
            x.globalAlpha *= 0.55;
            for (const r of range.getClientRects()) x.fillRect(r.left, r.top + r.height * 0.3, r.width, r.height * 0.36);
            x.globalAlpha /= 0.55;
            return;
        }
        if (node.nodeType !== 1 || node.localName === "template") return;
        const st = style(node), r = node.getBoundingClientRect();
        if (st.display === "none" || st.visibility === "hidden" || +st.opacity < 0.02 || (r.height > 0 && (r.bottom < top || r.top > whole.bottom))) return;
        x.save();
        x.globalAlpha *= +st.opacity;
        if (r.width > 0 && r.height > 0) {
            const shape = () => { x.beginPath(); x.roundRect(r.left, r.top, r.width, r.height, corners(st, r.width, r.height)); };
            if (st.backgroundColor !== "rgba(0, 0, 0, 0)") { shape(); x.fillStyle = st.backgroundColor; x.fill(); }
            if (st.backgroundImage.includes("linear-gradient")) {
                const colours = st.backgroundImage.match(/rgba?\([^)]+\)/g) ?? [], fade = x.createLinearGradient(0, r.top, 0, r.bottom);
                colours.forEach((c, i) => fade.addColorStop(i / Math.max(1, colours.length - 1), c));
                shape(); x.fillStyle = fade; x.fill();
            }
            if (node.localName === "canvas") { x.drawImage(node, r.left, r.top, r.width, r.height); x.restore(); return; }
            if (st.overflowX !== "visible" || st.overflowY !== "visible") { shape(); x.clip(); }
        }
        if (node.localName !== "svg") for (const child of node.childNodes) walk(child);
        x.restore();
    };
    walk(element);
}
