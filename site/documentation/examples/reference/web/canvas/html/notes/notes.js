const canvas = document.querySelector("#pond");
const ctx = canvas.getContext("2d");
const still =
  matchMedia("(prefers-reduced-motion: reduce)");
const pads = [[0.22, 0.3, 30], [0.72, 0.62, 44],
  [0.55, 0.18, 20], [0.3, 0.76, 24]];

function draw(time) {
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  canvas.width = w * devicePixelRatio;
  canvas.height = h * devicePixelRatio;
  ctx.scale(devicePixelRatio, devicePixelRatio);

  const water = ctx.createLinearGradient(0, 0, 0, h);
  water.addColorStop(0, "#12606b");
  water.addColorStop(1, "#06262f");
  ctx.fillStyle = water;
  ctx.fillRect(0, 0, w, h);

  ctx.lineWidth = 1.5;
  for (const [i, [x, y, r]] of pads.entries()) {
    for (let k = 0; k < 3; k++) {
      const age = (time / 3000 + k / 3 + i / 4) % 1;
      ctx.strokeStyle =
        `rgb(190 240 235 / ${0.5 * (1 - age)})`;
      ctx.beginPath();
      ctx.arc(x * w, y * h, r + age * 90, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.fillStyle = "#4f9d55";
    ctx.beginPath();
    ctx.moveTo(x * w, y * h);
    ctx.arc(x * w, y * h, r, 0.4, Math.PI * 2 - 0.1);
    ctx.fill();
  }
  if (!still.matches) requestAnimationFrame(draw);
}

requestAnimationFrame(draw);
