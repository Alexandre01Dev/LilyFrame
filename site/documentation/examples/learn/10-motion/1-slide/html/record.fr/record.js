const find = (name) => document.querySelector(name);
const player = find(".away");
let out = false;

find("button").addEventListener("click", (event) => {
  out = !out;
  player.className = out ? "out" : "away";
  event.target.textContent = out ? "Le ranger" : "Le sortir";
});
