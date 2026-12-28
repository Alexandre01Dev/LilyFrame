const canvas = document.querySelector("#garden");
const ctx = canvas.getContext("2d");
const flowers = [];
let colour = "#f2674a";
let asked = 0;
let sun = { x: 0.7, y: 0.22 };

// Un pétale, tourné autant de fois qu’il y a de pétales.
function flower(x, y, size, colour, petals) {
  ctx.save();
  ctx.translate(x, y);
  ctx.fillStyle = colour;
  for (let i = 0; i < petals; i++) {
    ctx.rotate(2 * Math.PI / petals);
    ctx.beginPath();
    ctx.ellipse(0, -size * 0.6, size * 0.22, size * 0.42,
      0, 0, 2 * Math.PI);
    ctx.fill();
  }
  ctx.fillStyle = "#5b2c1f";
  ctx.beginPath();
  ctx.arc(0, 0, size * 0.26, 0, 2 * Math.PI);
  ctx.fill();
  ctx.restore();
}

// Du sol jusqu’au point, puis la fleur.
function plant({ x, y, colour, petals, born }, now) {
  const h = canvas.clientHeight;
  // 0 quand on la plante, 1 une seconde après.
  const age = Math.min(1, (now - born) / 1000);
  const up = h + (y - h) * Math.min(1, age * 1.6);
  ctx.strokeStyle = "#2f7a4b";
  ctx.lineWidth = 5;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(x, h);
  ctx.quadraticCurveTo(x - 26 * age, (h + up) / 2, x, up);
  ctx.stroke();
  const open = Math.max(0, age * 2 - 1);
  flower(x, up, 46 * open, colour, petals);
  return age < 1;
}

// Le ciel, puis sa lumière autour du soleil.
function light(w, h) {
  const x = sun.x * w, y = sun.y * h;
  const noon = 1 - Math.abs(sun.x * 2 - 1);
  const sky = ctx.createLinearGradient(0, 0, 0, h);
  sky.addColorStop(0, `hsl(${255 - noon * 50} 60% 62%)`);
  sky.addColorStop(1, `hsl(${18 + noon * 22} 90% ${78 + noon * 12}%)`);
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, w, h);
  const glow = ctx.createRadialGradient(x, y, 20, x, y, 240);
  glow.addColorStop(0, "#fff1c4e0");
  glow.addColorStop(1, "#fff1c400");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = "#fff8df";
  ctx.beginPath();
  ctx.arc(x, y, 34, 0, 2 * Math.PI);
  ctx.fill();
}

// Demande une autre image, tant que quelque chose pousse.
function draw(now) {
  asked = 0;
  // Autant de points que l’écran en a à cet endroit.
  const w = canvas.clientWidth, h = canvas.clientHeight;
  canvas.width = w * devicePixelRatio;
  canvas.height = h * devicePixelRatio;
  ctx.scale(devicePixelRatio, devicePixelRatio);
  light(w, h);
  let growing = false;
  for (const one of flowers) {
    if (plant(one, now)) growing = true;
  }
  if (growing) again();
}
function again() {
  asked ||= requestAnimationFrame(draw);
}

canvas.addEventListener("click", (e) => {
  const petals = 6 + flowers.length % 5 * 2;
  const place = { x: e.offsetX, y: e.offsetY };
  const born = performance.now();
  flowers.push({ ...place, colour, petals, born });
  again();
});
canvas.addEventListener("pointermove", (e) => {
  sun = { x: e.offsetX / canvas.clientWidth,
    y: e.offsetY / canvas.clientHeight };
  again();
});

const pots = document.querySelectorAll("nav [value]");
function choose(next) {
  colour = next;
  for (const one of pots) {
    one.setAttribute("aria-pressed", one.value === next);
  }
}
for (const one of pots) {
  one.addEventListener("click", () => choose(one.value));
}
choose(colour);
document.querySelector(".again").addEventListener("click", () => {
  flowers.length = 0;
  again();
});

flowers.push(
  { x: 92, y: 210, colour: "#8d6bea", petals: 12, born: 0 },
  { x: 262, y: 150, colour: "#f7c23c", petals: 8, born: 0 },
);
new ResizeObserver(again).observe(canvas);
