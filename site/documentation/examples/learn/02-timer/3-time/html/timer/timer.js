const find = (name) => document.querySelector(name);
const teas = document.querySelectorAll(".teas button");
let tea = 240;
let left = 240;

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
}

for (const one of teas) {
  one.addEventListener("click", () => {
    tea = left = Number(one.value);
    draw();
  });
}

function tick() {
  if (left > 0) left = left - 1;
  draw();
}
find(".go").addEventListener("click", () => {
  setInterval(tick, 1000);
});

draw();
