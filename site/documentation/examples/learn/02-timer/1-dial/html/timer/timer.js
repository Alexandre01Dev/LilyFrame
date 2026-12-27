const find = (name) => document.querySelector(name);
let left = 240;

// 90 seconds are read as 1:30.
function clock(seconds) {
  const rest = String(seconds % 60).padStart(2, "0");
  return `${Math.floor(seconds / 60)}:${rest}`;
}

function draw() {
  find(".ring").setAttribute("stroke-dasharray", `${left} 360`);
  find(".time").textContent = clock(left);
}

draw();
