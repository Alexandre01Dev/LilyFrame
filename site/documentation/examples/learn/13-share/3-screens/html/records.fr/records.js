import "./bar.js";
import { discs, follow, isLoved, loved } from "./music.js";
import { drawShelf } from "./shelf.js";

const main = document.querySelector("main");
const links = document.querySelectorAll("nav a");
const mine = () => discs.filter((disc) => isLoved(disc.id));

function draw() {
  const all = location.hash !== "#/loved";
  links[0].setAttribute("aria-current", all);
  links[1].setAttribute("aria-current", !all);
  links[1].querySelector("b").textContent = loved().length;
  drawShelf(main, all ? discs : mine());
  if (!all && loved().length === 0) {
    main.innerHTML = "<p>Rien encore. Appuyez sur un cœur.</p>";
  }
}
follow(draw);
addEventListener("hashchange", draw);
