// photos.js: the pictures of the chat's album: a lily pad that is delivered, measured, cut and shared. They are taken from the film of the same
// page (../computer/motion/film/), which draws the frogs; the first one is the cover.
import { film } from "../computer/motion/film/film.js";
import { scores } from "../computer/motion/film/score.js";

const story = film({ ...scores.en, title: " ", below: " " });
/** Which picture of the film, and which part of it: from where, how wide (in its 1280 x 720). */
const scenes = [[84, 90, 150, 1100], [22, 60, 180, 620], [53, 330, 180, 640], [66, 380, 0, 640], [75, 330, 60, 660], [98, 320, 190, 640], [149, 900, 380, 380]];

/** One picture in its place. */
export function picture(c, n, x, y, w, h) {
    const [at, left, top, wide] = scenes[n], k = 1280 / wide, whole = document.createElement("canvas");
    whole.width = Math.round(w * k); whole.height = Math.round((whole.width * 9) / 16);
    story.paint(whole.getContext("2d"), at, whole.width);
    const scale = whole.width / 1280;
    c.drawImage(whole, left * scale, Math.min(top * scale, whole.height - h), w, h, x, y, w, h);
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
