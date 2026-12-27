import "./jar.js";
import "./form.js";
import { all, follow } from "./orders.js";
import { row } from "./row.js";

const list = document.querySelector(".list ul");
const says = document.createElement("p");
list.after(says);
const tabs = document.querySelectorAll("nav button");
let shown = -1;

function draw() {
  const some = all().filter(
    (one) => shown < 0 || one.step === shown);
  for (const tab of tabs) {
    tab.setAttribute("aria-pressed", Number(tab.value) === shown);
  }
  list.replaceChildren(...some.map(row));
  says.hidden = some.length > 0;
  says.textContent = "Aucune commande ici.";
}
follow(draw);

for (const tab of tabs) {
  tab.addEventListener("click", () => {
    shown = Number(tab.value);
    draw();
  });
}
