import "./jar.js";
import "./form.js";
import { all, follow, setOrders } from "./orders.js";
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
  says.textContent = "No order here.";
}
follow(draw);

for (const tab of tabs) {
  tab.addEventListener("click", () => {
    shown = Number(tab.value);
    draw();
  });
}

async function load() {
  says.textContent = "The orders are coming.";
  try {
    const answer = await fetch("orders.json");
    if (!answer.ok) throw new Error(answer.status);
    setOrders(await answer.json());
  } catch {
    says.textContent = "The orders did not come.";
    const again = document.createElement("button");
    again.textContent = "Try again";
    again.addEventListener("click", load);
    says.append(again);
  }
}
load();
