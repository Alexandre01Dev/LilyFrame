const canvas = document.querySelector("#garden");
const ctx = canvas.getContext("2d");
const flowers = [];
let colour = "#f2674a";

// One petal, turned as many times as there are petals.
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

// From the ground up to the point, then the flower.
function plant({ x, y, colour, petals }) {
  const h = canvas.clientHeight;
  ctx.strokeStyle = "#2f7a4b";
  ctx.lineWidth = 5;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(x, h);
  ctx.quadraticCurveTo(x - 26, (h + y) / 2, x, y);
  ctx.stroke();
  flower(x, y, 46, colour, petals);
}

function draw() {
  // As many dots as the screen has at this place.
  const w = canvas.clientWidth, h = canvas.clientHeight;
  canvas.width = w * devicePixelRatio;
  canvas.height = h * devicePixelRatio;
  ctx.scale(devicePixelRatio, devicePixelRatio);
  for (const one of flowers) plant(one);
}

canvas.addEventListener("click", (e) => {
  const petals = 6 + flowers.length % 5 * 2;
  const place = { x: e.offsetX, y: e.offsetY };
  flowers.push({ ...place, colour, petals });
  draw();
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
  draw();
});

flowers.push(
  { x: 92, y: 210, colour: "#8d6bea", petals: 12 },
  { x: 262, y: 150, colour: "#f7c23c", petals: 8 },
);
new ResizeObserver(draw).observe(canvas);
