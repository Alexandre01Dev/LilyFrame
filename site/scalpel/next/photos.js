// photos.js: the logbook's pictures of the day, painted here: the hull on its slip, and six things around it.
const { PI, sin, cos } = Math;

/** A vertical fade over `h` pixels, its colours evenly spaced. */
const fade = (c, y, h, ...colours) => { const g = c.createLinearGradient(0, y, 0, y + h); colours.forEach((v, i) => g.addColorStop(i / (colours.length - 1), v)); return g; };
const fill = (c, style, x, y, w, h) => { c.fillStyle = style; c.fillRect(x, y, w, h); };
/** The same "chance" each time: 0 to 1. */
const chance = (n) => { const v = sin(n * 127.1 + 11.7) * 43758.5; return v - Math.floor(v); };

/** Short bright strokes on water, longer and further apart near us. */
function glints(c, w, top, h, colour, many, middle = 0.5, spread = 0.5) {
    c.fillStyle = colour;
    for (let i = 0; i < many; i++) {
        const d = chance(i) ** 1.6, long = w * (0.03 + 0.12 * d) * (0.4 + chance(i + 50));
        c.globalAlpha = 0.12 + 0.34 * chance(i + 90);
        c.fillRect(w * (middle + (chance(i + 30) - 0.5) * 2 * spread) - long / 2, top + h * d, long, Math.max(1, h * 0.012 + d * 2));
    }
    c.globalAlpha = 1;
}

const scenes = [
    // the hull on its slip, at the end of the day
    (c, w, h) => {
        fill(c, fade(c, 0, h * 0.62, "#46507F", "#C9798A", "#F6BE84"), 0, 0, w, h * 0.62);
        fill(c, "#3A3350", 0, h * 0.585, w, h * 0.035);
        fill(c, fade(c, h * 0.62, h * 0.38, "#E3A183", "#7C5A7D", "#2E2E4C"), 0, h * 0.62, w, h * 0.38);
        glints(c, w, h * 0.63, h * 0.36, "#FFE0B0", 60, 0.3, 0.3);
        fill(c, "#8C5F3C", w * 0.3, 0, w * 0.011, h * 0.5);
        const sheer = (t) => h * (0.3 - 0.13 * t * t + 0.1 * sin(t * PI)), keel = (t) => h * (0.8 - 0.34 * Math.max(0, t - 0.74) ** 1.25 * 4), at = (t) => w * (0.15 + 0.74 * t - 0.055 * (1 - t));
        const strake = (k, l) => { c.beginPath(); for (let i = 0; i <= 40; i++) { const t = i / 40; c.lineTo(at(t), sheer(t) + (keel(t) - sheer(t)) * k); } for (let i = 40; i >= 0; i--) { const t = i / 40; c.lineTo(at(t) + (l === 1 ? w * 0.012 * (1 - t) : 0), sheer(t) + (keel(t) - sheer(t)) * l); } c.closePath(); };
        for (let i = 0; i < 7; i++) { strake(i / 7, (i + 1) / 7); c.fillStyle = i === 0 ? "#C98746" : fade(c, h * (0.25 + i * 0.075), h * 0.09, "#2B7A67", "#134438"); c.fill(); c.strokeStyle = "#0B2A24"; c.lineWidth = 1.4; c.stroke(); }
        c.strokeStyle = "#F0DDB6"; c.lineWidth = 3; c.beginPath(); for (let i = 0; i <= 40; i++) { const t = i / 40; c.lineTo(at(t), sheer(t) + (keel(t) - sheer(t)) * 0.72); } c.stroke();
        c.fillStyle = "#5B3A26"; for (const t of [0.2, 0.46, 0.7]) { c.fillRect(at(t), h * 0.5, w * 0.014, h * 0.42); }
        fill(c, "#2A2036", 0, h * 0.9, w, h * 0.1);
    },
    // a coil of new rope
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#5C4632", "#3B2C20"), 0, 0, w, h);
        for (let i = 1; i < 5; i++) fill(c, "#00000040", 0, (h * i) / 5, w, 2);
        for (let i = 9; i > 1; i--) { const r = h * 0.05 * i; c.lineWidth = h * 0.047; c.strokeStyle = i % 2 ? "#E9D5A6" : "#D6BC84"; c.beginPath(); c.ellipse(w * 0.5, h * 0.52, r * 1.12, r, 0, 0, 2 * PI); c.stroke(); c.lineWidth = 1; c.strokeStyle = "#8D713F90"; for (let a = 0; a < 40; a++) { const q = (a / 40) * 2 * PI + i; c.beginPath(); c.moveTo(w * 0.5 + cos(q) * r * 1.2, h * 0.52 + sin(q) * r * 1.07); c.lineTo(w * 0.5 + cos(q + 0.12) * r * 1.04, h * 0.52 + sin(q + 0.12) * r * 0.93); c.stroke(); } }
    },
    // wet varnish, and the plank still dry
    (c, w, h) => {
        for (let i = 0; i < 5; i++) { const y = (h * i) / 5, wet = i < 3; fill(c, fade(c, y, h / 5, wet ? "#C4793A" : "#D9BE95", wet ? "#8E4A1E" : "#C6A677"), 0, y, w, h / 5); c.strokeStyle = wet ? "#6B341330" : "#A9845480"; c.lineWidth = 1; for (let l = 0; l < 4; l++) { c.beginPath(); c.moveTo(0, y + (h / 5) * (0.2 + l * 0.2)); c.quadraticCurveTo(w * chance(i * 7 + l), y + (h / 5) * (0.1 + l * 0.24), w, y + (h / 5) * (0.2 + l * 0.2)); c.stroke(); } fill(c, "#2A140A90", 0, y + h / 5 - 2, w, 2); if (wet) { c.globalAlpha = 0.5; fill(c, "#FFE3B8", 0, y + h * 0.035, w * (0.5 + 0.4 * chance(i)), 2.5); c.globalAlpha = 1; } }
        c.save(); c.translate(w * 0.7, h * 0.56); c.rotate(-0.5); c.fillStyle = "#E9E2D2"; c.fillRect(-w * 0.055, -h * 0.02, w * 0.11, h * 0.16); c.fillStyle = "#B9B4AA"; c.fillRect(-w * 0.055, h * 0.14, w * 0.11, h * 0.06); c.fillStyle = "#1D5C7A"; c.beginPath(); c.roundRect(-w * 0.03, h * 0.2, w * 0.06, h * 0.4, w * 0.02); c.fill(); c.restore();
    },
    // the pier in the morning
    (c, w, h) => {
        fill(c, fade(c, 0, h * 0.5, "#BFD9DE", "#F3E3CB"), 0, 0, w, h * 0.5); fill(c, "#8BA5A8", 0, h * 0.46, w, h * 0.04);
        fill(c, fade(c, h * 0.5, h * 0.5, "#D9DCCF", "#6F989F"), 0, h * 0.5, w, h * 0.5); glints(c, w, h * 0.52, h * 0.46, "#FFFFFF", 34);
        for (let i = 0; i < 5; i++) { const x = w * (0.14 + i * 0.16), k = 0.5 + i * 0.16; c.fillStyle = "#3F4B4C"; c.fillRect(x, h * (0.54 - 0.24 * k), w * 0.022 * k * 1.6, h * 0.24 * k + h * 0.06 * i); c.globalAlpha = 0.3; c.fillRect(x, h * (0.54 + 0.06 * i), w * 0.022 * k * 1.6, h * 0.22 * k); c.globalAlpha = 1; }
    },
    // the sail, tried on the grass
    (c, w, h) => {
        fill(c, fade(c, 0, h * 0.8, "#3F7FB5", "#A9D2E6"), 0, 0, w, h * 0.8); fill(c, fade(c, h * 0.78, h * 0.22, "#7FA35B", "#4C7440"), 0, h * 0.78, w, h * 0.22);
        c.fillStyle = "#F7F2E6"; c.beginPath(); c.moveTo(w * 0.52, h * 0.06); c.quadraticCurveTo(w * 0.86, h * 0.44, w * 0.88, h * 0.76); c.lineTo(w * 0.5, h * 0.76); c.closePath(); c.fill();
        c.strokeStyle = "#C9BFA5"; c.lineWidth = 1.5; for (let i = 1; i < 5; i++) { c.beginPath(); c.moveTo(w * 0.515 - i, h * (0.06 + 0.14 * i)); c.quadraticCurveTo(w * (0.6 + 0.03 * i), h * (0.1 + 0.14 * i), w * (0.6 + 0.066 * i), h * (0.09 + 0.14 * i)); c.stroke(); }
        c.fillStyle = "#E0CFAE"; c.beginPath(); c.moveTo(w * 0.47, h * 0.18); c.quadraticCurveTo(w * 0.28, h * 0.5, w * 0.2, h * 0.74); c.lineTo(w * 0.46, h * 0.72); c.closePath(); c.fill(); fill(c, "#7B5434", w * 0.483, h * 0.02, w * 0.014, h * 0.78);
    },
    // two tins of paint, seen from above
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#D8D2C4", "#BDB5A3"), 0, 0, w, h);
        for (const [x, y, r, dark, light] of [[0.36, 0.46, 0.33, "#17594B", "#2B8570"], [0.74, 0.66, 0.24, "#A33A2A", "#D05A41"]]) { c.fillStyle = "#00000030"; c.beginPath(); c.ellipse(w * x + 5, h * y + 6, h * r * 1.08, h * r * 1.08, 0, 0, 7); c.fill(); c.fillStyle = "#9FA5A6"; c.beginPath(); c.arc(w * x, h * y, h * r * 1.07, 0, 7); c.fill(); c.fillStyle = "#E7EAEA"; c.beginPath(); c.arc(w * x, h * y, h * r, 0, 7); c.fill(); c.fillStyle = fade(c, h * (y - r), h * r * 2, light, dark); c.beginPath(); c.arc(w * x, h * y, h * r * 0.9, 0, 7); c.fill(); c.strokeStyle = "#ffffff70"; c.lineWidth = 3; c.beginPath(); c.arc(w * x, h * y, h * r * 0.62, 3.5, 4.6); c.stroke(); }
    },
    // the lake in the evening
    (c, w, h) => {
        fill(c, fade(c, 0, h * 0.42, "#2B3A67", "#D98C7A"), 0, 0, w, h * 0.42); c.fillStyle = "#FFE7B5"; c.beginPath(); c.arc(w * 0.62, h * 0.37, h * 0.065, 0, 7); c.fill();
        fill(c, "#232B49", 0, h * 0.385, w, h * 0.04); fill(c, fade(c, h * 0.42, h * 0.58, "#C27F7C", "#3C3F6B", "#171D38"), 0, h * 0.42, w, h * 0.58); glints(c, w, h * 0.43, h * 0.55, "#FFE2A8", 60, 0.62, 0.16);
    },
];

/** One picture in its place: painted, then its corners a little darker, as a lens leaves them. */
function picture(c, n, x, y, w, h) {
    c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip(); c.translate(x, y);
    scenes[n](c, w, h);
    const g = c.createRadialGradient(w / 2, h / 2, h * 0.4, w / 2, h / 2, w * 0.72); g.addColorStop(0, "#0000"); g.addColorStop(1, "#0000003d");
    fill(c, g, 0, 0, w, h);
    c.restore();
}

/** The gallery on `canvas`: the function given back paints the cover, then the others one after another. `drawn` is told of each. */
export function paint(canvas, drawn) {
    const c = canvas.getContext("2d"), { width: w, height: h } = canvas, gap = 10;
    const small = (w - gap * 2) / 3, low = small * 0.72, cover = h - low * 2 - gap * 2;
    let timer = 0;
    return () => {
        clearTimeout(timer);
        c.clearRect(0, 0, w, h);
        picture(c, 0, 0, 0, w, cover);
        let n = 0;
        const next = () => {
            picture(c, n + 1, (n % 3) * (small + gap), cover + gap + Math.floor(n / 3) * (low + gap), small, low);
            drawn();
            n += 1;
            if (n < 6) timer = setTimeout(next, 220);
        };
        next();
    };
}
