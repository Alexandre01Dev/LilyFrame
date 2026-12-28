const find = (name) => document.querySelector(name);
const teas = document.querySelectorAll(".teas button");
let tea = 240;
let left = 240;
let timer = 0;

// 90 secondes se lisent 1:30.
function clock(seconds) {
  const rest = String(seconds % 60).padStart(2, "0");
  return `${Math.floor(seconds / 60)}:${rest}`;
}

function draw() {
  find(".ring").setAttribute("stroke-dasharray", `${left} 360`);
  find(".time").textContent = clock(left);
  for (const one of teas) {
    one.setAttribute("aria-pressed", Number(one.value) === tea);
  }
  find(".go").textContent = timer ? "Pause" : "Démarrer";
}

for (const one of teas) {
  one.addEventListener("click", () => {
    tea = left = Number(one.value);
    draw();
  });
}

function stop() {
  clearInterval(timer);
  timer = 0;
}
function tick() {
  if (left > 0) left = left - 1;
  draw();
}
find(".go").addEventListener("click", () => {
  if (timer) stop();
  else timer = setInterval(tick, 1000);
  draw();
});

draw();
