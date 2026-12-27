const find = (name) => document.querySelector(name);
const buttons = document.querySelectorAll("button");
let floor = 0;

function draw() {
  find("b").textContent = floor;
  find(".cabin").dataset.floor = floor;
  buttons.forEach((button, n) =>
    button.setAttribute("aria-pressed", n === floor));
}

buttons.forEach((button, n) =>
  button.addEventListener("click", () => {
    floor = n;
    draw();
  }));
draw();
