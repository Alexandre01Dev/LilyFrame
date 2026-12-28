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
  one.firstChild.addEventListener("click", () => pick(star.id));
  return one;
}

function fill() {
  const list = sky.querySelector("ul");
  list.replaceChildren(...stars.map(line));
}

function pick(id) {
  chosen = id;
  const fresh = document.createElement("div");
  fresh.className = "sky";
  fresh.innerHTML = "<ul></ul>";
  const old = sky;
  sky = fresh;
  fill();
  old.replaceWith(fresh);
}

fill();
