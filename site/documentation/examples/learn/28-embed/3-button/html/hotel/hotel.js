const here = globalThis.lilyframe;
const program = here?.watch ? here : pretend;
const find = (name) => document.querySelector(name);
const buttons = document.querySelectorAll("button");

function draw(floor) {
  find("b").textContent = floor;
  find(".cabin").dataset.floor = floor;
  buttons.forEach((button, n) =>
    button.setAttribute("aria-pressed", n === floor));
}

buttons.forEach((button, n) =>
  button.addEventListener("click", () => program.app.go(n)));
program.watch("floor", draw);
