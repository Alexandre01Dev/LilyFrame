const canvas = document.querySelector("#garden");
const ctx = canvas.getContext("2d");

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
  plant({ x: 188, y: 190, colour: "#f2674a", petals: 9 });
}

new ResizeObserver(draw).observe(canvas);
