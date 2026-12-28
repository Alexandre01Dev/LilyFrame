import { dots } from "./jar.js";

export function row(order) {
  const line = document.createElement("li");
  line.dataset.step = order.step;
  line.innerHTML = `<b></b>
    <span class="dots">${dots(order.jars)}</span>
  `;
  line.firstChild.textContent = order.name;
  return line;
}
