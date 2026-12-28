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

function fill() {
  const list = sky.querySelector("ul");
  list.style.height = `${high * 1000}px`;
  const first = Math.floor(sky.scrollTop / high);
  const seen = stars.slice(first, first + 10);
  list.replaceChildren(...seen.map(line));
}

function pick(id) {
  chosen = id;
  const fresh = document.createElement("div");
  fresh.className = "sky";
  fresh.innerHTML = "<ul></ul>";
  fresh.addEventListener("scroll", fill);
  const old = sky;
  sky = fresh;
  fill();
  old.replaceWith(fresh);
}

sky.addEventListener("scroll", fill);
fill();
