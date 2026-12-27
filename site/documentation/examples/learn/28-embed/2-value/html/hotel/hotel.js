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

program.watch("floor", draw);
