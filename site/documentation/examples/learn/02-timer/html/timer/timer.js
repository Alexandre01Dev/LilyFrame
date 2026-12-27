const find = (name) => document.querySelector(name);
const teas = document.querySelectorAll(".teas button");
let tea = 240;
let left = 240;
let timer = 0;

// 90 seconds are read as 1:30.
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
  find(".go").textContent = timer ? "Pause" : "Start";
  const ready = left === 0;
  find("main").className = ready ? "ready" : "steeping";
  find(".word").textContent = ready ? "Your tea is ready" : "";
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
  left = left - 1;
  if (left === 0) stop();
  draw();
}
find(".go").addEventListener("click", () => {
  if (timer) stop();
  else {
    if (left === 0) left = tea;
    timer = setInterval(tick, 1000);
  }
  draw();
});

draw();
