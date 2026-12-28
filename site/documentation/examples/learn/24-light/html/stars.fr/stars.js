import { catalogue } from "./sky.js";

const stars = catalogue();
let sky = document.querySelector(".sky");
let chosen = 2;

function line(star) {
  const one = document.createElement("li");
  one.innerHTML = `<button aria-pressed="${star.id === chosen}">
    <i data-size="${star.size}"></i>
    <b>${star.name}</b>
    <span>${star.far} années-lumière</span>
  </button>`;
  one.style.top = `${high * star.id}px`;
  one.firstChild.addEventListener("click", () => pick(star.id));
  return one;
}

// La hauteur d’une ligne, comme dans stars.css.
const high = 48;
const made = new Map();

function fill() {
  const list = sky.querySelector("ul");
  list.style.height = `${high * 1000}px`;
  const first = Math.floor(sky.scrollTop / high);
  const seen = stars.slice(first, first + 10);
  for (const [id, one] of made) {
    if (seen.some((star) => star.id === id)) continue;
    one.remove();
    made.delete(id);
  }
  for (const star of seen) {
    if (made.has(star.id)) continue;
    made.set(star.id, line(star));
    list.append(made.get(star.id));
  }
}

function pick(id) {
  const press = (one, on) => made.get(one)?.firstChild
    .setAttribute("aria-pressed", on);
  press(chosen, false);
  press(id, true);
  chosen = id;
}

sky.addEventListener("scroll", fill);
fill();
