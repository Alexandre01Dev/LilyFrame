import { dots } from "./jar.js";
import { advance } from "./orders.js";

const next = ["It is ready", "Hand over"];

export function row(order) {
  const line = document.createElement("li");
  line.dataset.step = order.step;
  line.innerHTML = `<b></b>
    <span class="dots">${dots(order.jars)}</span>
    ${order.step < 2 ? `<button>${next[order.step]}</button>`
      : "<span>given</span>"}`;
  line.firstChild.textContent = order.name;
  line.querySelector("button")
    ?.addEventListener("click", () => advance(order.id));
  return line;
}
