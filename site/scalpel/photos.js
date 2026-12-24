// photos.js: the logbook's pictures, drawn here: water, sky and a hull, at six hours of the day.
const skies = [["#F9C27B", "#D96C5B", "#3A3F63"], ["#BFE3EA", "#7DB7C9", "#2E5F73"], ["#F4D9B0", "#C99B6E", "#5B4636"], ["#8FB7D9", "#4B7BA6", "#1E3A56"], ["#F2A7A0", "#8E5C86", "#2B2948"], ["#DDE8D2", "#8FB08C", "#3B5A4A"]];

function picture(c, x, y, w, h, n) {
    const [high, low, deep] = skies[n % skies.length];
    const line = y + h * (0.5 + 0.08 * Math.sin(n * 2.1));
    c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip();
    const sky = c.createLinearGradient(0, y, 0, line); sky.addColorStop(0, low); sky.addColorStop(1, high);
    c.fillStyle = sky; c.fillRect(x, y, w, h);
    const water = c.createLinearGradient(0, line, 0, y + h); water.addColorStop(0, low); water.addColorStop(1, deep);
    c.fillStyle = water; c.fillRect(x, line, w, h);
    c.fillStyle = deep; c.globalAlpha = 0.55; c.fillRect(x, line - h * 0.035, w, h * 0.035); c.globalAlpha = 1;
    // the hull, its mast, and what the water gives back
    const cx = x + w * (0.32 + 0.36 * ((n * 0.37) % 1)), s = h * 0.34;
    c.fillStyle = deep; c.beginPath(); c.moveTo(cx - s * 0.9, line - s * 0.16); c.quadraticCurveTo(cx, line + s * 0.3, cx + s, line - s * 0.24); c.quadraticCurveTo(cx + s * 0.1, line - s * 0.06, cx - s * 0.9, line - s * 0.16); c.fill();
    c.fillRect(cx - 1, line - s * 1.25, Math.max(1.5, w * 0.008), s * 1.2);
    c.globalAlpha = 0.28; c.fillStyle = high; for (let i = 0; i < 6; i++) c.fillRect(cx - s * (0.5 - i * 0.04), line + s * (0.22 + i * 0.16), s * (0.9 - i * 0.12), 1.5);
    c.restore();
}

/** Draws the gallery: the cover, then the others, one after another. */
export function photos(canvas) {
    const c = canvas.getContext("2d"), { width: w, height: h } = canvas, gap = 10;
    c.clearRect(0, 0, w, h);
    const small = (w - gap * 2) / 3, cover = h - small * 0.72 * 2 - gap * 2;
    picture(c, 0, 0, w, cover, 0);
    let n = 1;
    const still = matchMedia("(prefers-reduced-motion:reduce)").matches;
    const next = () => {
        if (n > 6 || !canvas.isConnected) return;
        const i = n - 1;
        picture(c, (i % 3) * (small + gap), cover + gap + Math.floor(i / 3) * (small * 0.72 + gap), small, small * 0.72, n);
        n += 1;
        if (still) next(); else setTimeout(next, 260);
    };
    next();
}
