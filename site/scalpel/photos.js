// photos.js: the pictures of the chat's album, painted here: Saturday's pizza, and six things around it.
const { PI, sin, cos } = Math;

/** A vertical fade over `h` pixels, its colours evenly spaced. */
const fade = (c, y, h, ...colours) => { const g = c.createLinearGradient(0, y, 0, y + h); colours.forEach((v, i) => g.addColorStop(i / (colours.length - 1), v)); return g; };
const glow = (c, x, y, r, ...colours) => { const g = c.createRadialGradient(x, y, 0, x, y, r); colours.forEach((v, i) => g.addColorStop(i / (colours.length - 1), v)); return g; };
const fill = (c, style, x, y, w, h) => { c.fillStyle = style; c.fillRect(x, y, w, h); };
const round = (c, style, x, y, r, ry = r, turn = 0) => { c.fillStyle = style; c.beginPath(); c.ellipse(x, y, r, ry, turn, 0, 2 * PI); c.fill(); };
/** The same "chance" each time: 0 to 1. */
const chance = (n) => { const v = sin(n * 127.1 + 11.7) * 43758.5; return v - Math.floor(v); };
const leaf = (c, x, y, r, turn, colour = "#2E8B4F") => { c.save(); c.translate(x, y); c.rotate(turn); c.fillStyle = colour; c.beginPath(); c.moveTo(0, -r); c.bezierCurveTo(r * 0.8, -r * 0.5, r * 0.6, r * 0.7, 0, r); c.bezierCurveTo(-r * 0.6, r * 0.7, -r * 0.8, -r * 0.5, 0, -r); c.fill(); c.strokeStyle = "#8CCB84"; c.lineWidth = Math.max(1, r * 0.08); c.beginPath(); c.moveTo(0, -r * 0.7); c.lineTo(0, r * 0.7); c.stroke(); c.restore(); };
/** A pizza from above. `from`, `to`: the part that is left, in turns. */
function pizza(c, x, y, r, from = 0, to = 1) {
    c.save(); c.translate(x, y); c.beginPath(); if (to - from < 1) c.moveTo(0, 0); c.arc(0, 0, r, from * 2 * PI, to * 2 * PI); c.closePath(); c.save(); c.clip();
    round(c, "#E2B577", 0, 0, r); round(c, "#EFCB95", 0, 0, r * 0.95); round(c, "#C93F26", 0, 0, r * 0.83); round(c, "#E25C3C", 0, 0, r * 0.8);
    for (let i = 0; i < 11; i++) { const a = i * 2.4 + 0.3, d = r * (0.16 + 0.5 * chance(i + 3)); round(c, "#0000001F", cos(a) * d + r * 0.015, sin(a) * d + r * 0.02, r * (0.12 + 0.05 * chance(i))); round(c, "#FFF6E3", cos(a) * d, sin(a) * d, r * (0.12 + 0.05 * chance(i))); }
    for (let i = 0; i < 6; i++) { const a = i * 1.05 + 0.2, d = r * (0.3 + 0.34 * chance(i + 40)); leaf(c, cos(a) * d, sin(a) * d, r * 0.13, a * 2.2); }
    for (let i = 0; i < 8; i++) { const a = i * 0.83 + 0.7, d = r * (0.26 + 0.46 * chance(i + 60)); round(c, "#33263F", cos(a) * d, sin(a) * d, r * 0.062); round(c, "#E25C3C", cos(a) * d, sin(a) * d, r * 0.025); }
    c.restore(); c.restore();
}

const scenes = [
    // the pizza on its cloth, one slice already gone
    (c, w, h) => {
        fill(c, "#2F63A8", 0, 0, w, h);
        c.fillStyle = "#FFFFFF17"; for (let x = -1; x < 14; x += 2) c.fillRect((x * w) / 12, 0, w / 12, h); for (let y = 0; y < 9; y += 2) c.fillRect(0, (y * w) / 12, w, w / 12);
        round(c, "#0B224633", w * 0.4 + 9, h * 0.62 + 12, h * 0.8); round(c, "#F4EBDD", w * 0.4, h * 0.6, h * 0.8); round(c, "#E5D8C3", w * 0.4, h * 0.6, h * 0.75);
        pizza(c, w * 0.4, h * 0.6, h * 0.7, 0.02, 0.86);
        for (const [x, y, r, drink] of [[0.8, 0.24, 0.17, "#B5312B"], [0.92, 0.7, 0.2, "#F2B829"]]) { round(c, "#0B224638", w * x + 7, h * y + 9, h * r); round(c, "#DCE9F2", w * x, h * y, h * r); round(c, drink, w * x, h * y, h * r * 0.84); round(c, "#FFFFFF66", w * x - h * r * 0.3, h * y - h * r * 0.34, h * r * 0.2, h * r * 0.1, -0.7); }
    },
    // the basil at the window
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#BFE3EE", "#F8EBCF"), 0, 0, w, h); fill(c, "#FFFFFFA0", w * 0.47, 0, w * 0.03, h * 0.82); fill(c, "#E9DDC8", 0, h * 0.8, w, h * 0.2); fill(c, "#CDBEA3", 0, h * 0.8, w, h * 0.02);
        c.fillStyle = "#C2613C"; c.beginPath(); c.moveTo(w * 0.33, h * 0.56); c.lineTo(w * 0.67, h * 0.56); c.lineTo(w * 0.62, h * 0.9); c.lineTo(w * 0.38, h * 0.9); c.fill(); fill(c, "#D67A50", w * 0.31, h * 0.52, w * 0.38, h * 0.09);
        for (let i = 0; i < 22; i++) { const a = -PI * chance(i + 7), d = h * (0.08 + 0.28 * chance(i + 21)); leaf(c, w * 0.5 + cos(a) * d * 1.25, h * 0.46 + sin(a) * d, h * (0.075 + 0.05 * chance(i)), a + PI / 2 + (chance(i + 9) - 0.5), i % 3 ? "#2E8B4F" : "#3FA763"); }
    },
    // the oven, and what is in it
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#2A2D36", "#15171C"), 0, 0, w, h); c.fillStyle = "#4A4E5A"; c.beginPath(); c.roundRect(w * 0.12, h * 0.1, w * 0.76, h * 0.055, h * 0.03); c.fill();
        c.save(); c.beginPath(); c.roundRect(w * 0.12, h * 0.26, w * 0.76, h * 0.6, h * 0.07); c.clip(); fill(c, fade(c, h * 0.26, h * 0.6, "#8A2B0C", "#FF9A3A", "#A33A10"), 0, 0, w, h); fill(c, glow(c, w * 0.5, h * 0.5, w * 0.45, "#FFE09A", "#FFE09A00"), 0, 0, w, h);
        round(c, "#B06A2A", w * 0.5, h * 0.64, w * 0.27, h * 0.105); round(c, "#E2B577", w * 0.5, h * 0.62, w * 0.27, h * 0.1); round(c, "#D8492C", w * 0.5, h * 0.612, w * 0.225, h * 0.075); for (let i = 0; i < 6; i++) round(c, "#FFF1D2", w * (0.36 + i * 0.055), h * (0.59 + 0.045 * chance(i)), w * 0.028, h * 0.02);
        c.strokeStyle = "#3A1406"; c.lineWidth = Math.max(1.5, h * 0.012); for (let i = 0; i < 9; i++) { c.beginPath(); c.moveTo(w * (0.1 + i * 0.1), h * 0.76); c.lineTo(w * (0.08 + i * 0.105), h * 0.88); c.stroke(); } c.restore();
    },
    // the table, once it is dark
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#2A1B3D", "#57284A", "#2B1420"), 0, 0, w, h); fill(c, fade(c, h * 0.78, h * 0.22, "#7A3B34", "#3A1A1C"), 0, h * 0.78, w, h * 0.22);
        for (const [x, top, k] of [[0.26, 0.42, 1], [0.52, 0.3, 1.15], [0.77, 0.5, 0.9]]) { fill(c, glow(c, w * x, h * (top - 0.07), h * 0.42 * k, "#FFC46A88", "#FF8A3A22", "#FF8A3A00"), 0, 0, w, h); c.fillStyle = "#F7EAD2"; c.beginPath(); c.roundRect(w * x - w * 0.028 * k, h * top, w * 0.056 * k, h * (0.84 - top), w * 0.012); c.fill(); round(c, "#FFE9A8", w * x, h * (top - 0.075), w * 0.02 * k, h * 0.07 * k); round(c, "#FF9A3A", w * x, h * (top - 0.045), w * 0.011 * k, h * 0.03 * k); }
    },
    // the game, two dice on green
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#1E7A57", "#125240"), 0, 0, w, h);
        for (const [x, y, s, turn, spots] of [[0.36, 0.44, 0.36, -0.28, [[-1, -1], [1, 1], [0, 0], [-1, 1], [1, -1]]], [0.7, 0.62, 0.32, 0.4, [[-1, -1], [1, 1], [-1, 0], [1, 0], [-1, 1], [1, -1]]]]) { const a = h * s; c.save(); c.translate(w * x, h * y); c.rotate(turn); c.fillStyle = "#00000038"; c.beginPath(); c.roundRect(-a / 2 + 5, -a / 2 + 8, a, a, a * 0.2); c.fill(); c.fillStyle = fade(c, -a / 2, a, "#FFFFFF", "#E7E3D9"); c.beginPath(); c.roundRect(-a / 2, -a / 2, a, a, a * 0.2); c.fill(); for (const [px, py] of spots) round(c, "#B5312B", px * a * 0.26, py * a * 0.26, a * 0.085); c.restore(); }
    },
    // two tomatoes on the board
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#D9A86C", "#B98246"), 0, 0, w, h); c.strokeStyle = "#8E5B2A40"; c.lineWidth = 1.5; for (let i = 0; i < 9; i++) { c.beginPath(); c.moveTo(0, h * (i / 8)); c.quadraticCurveTo(w * chance(i), h * (i / 8 + 0.06 * (chance(i + 5) - 0.5)), w, h * (i / 8 + 0.03)); c.stroke(); }
        for (const [x, y, r] of [[0.36, 0.46, 0.32], [0.74, 0.62, 0.25]]) { round(c, "#5A2A1050", w * x + 6, h * y + 9, h * r); c.fillStyle = glow(c, w * x - h * r * 0.3, h * y - h * r * 0.35, h * r * 1.5, "#FF7A5A", "#DB3A28", "#A8231A"); c.beginPath(); c.arc(w * x, h * y, h * r, 0, 7); c.fill(); for (let i = 0; i < 5; i++) leaf(c, w * x + cos(i * 1.256 + x) * h * r * 0.2, h * y + sin(i * 1.256 + x) * h * r * 0.2, h * r * 0.24, i * 1.256 + x + PI / 2, "#3C8A46"); round(c, "#FFFFFF80", w * x - h * r * 0.42, h * y - h * r * 0.46, h * r * 0.13, h * r * 0.07, -0.8); }
    },
    // the roofs, on the way home
    (c, w, h) => {
        fill(c, fade(c, 0, h, "#1B2450", "#5B4A83", "#E58A6E"), 0, 0, w, h); round(c, "#FFF1CF", w * 0.76, h * 0.24, h * 0.09); round(c, "#2A2F61", w * 0.735, h * 0.215, h * 0.08);
        for (const [x, y, wide, colour] of [[-0.05, 0.52, 0.34, "#2B2450"], [0.24, 0.62, 0.3, "#1F1A3E"], [0.5, 0.48, 0.28, "#2B2450"], [0.74, 0.6, 0.34, "#1F1A3E"]]) { c.fillStyle = colour; c.beginPath(); c.moveTo(w * x, h); c.lineTo(w * x, h * (y + 0.12)); c.lineTo(w * (x + wide / 2), h * y); c.lineTo(w * (x + wide), h * (y + 0.12)); c.lineTo(w * (x + wide), h); c.fill(); for (let i = 0; i < 4; i++) if (chance(i + x * 70) > 0.35) fill(c, "#FFD27A", w * (x + wide * (0.2 + 0.36 * (i % 2))), h * (y + 0.18 + 0.16 * (i >> 1)), w * 0.045, h * 0.075); }
    },
];

/** One picture in its place: painted, then its corners a little darker, as a lens leaves them. */
export function picture(c, n, x, y, w, h) {
    c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip(); c.translate(x, y);
    scenes[n](c, w, h);
    const g = c.createRadialGradient(w / 2, h / 2, h * 0.4, w / 2, h / 2, w * 0.72); g.addColorStop(0, "#0000"); g.addColorStop(1, "#00000030");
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
