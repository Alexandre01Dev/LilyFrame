import { discs, follow, playing } from "./music.js";

const bar = document.querySelector(".bar");

follow(() => {
  const disc = discs[playing() - 1];
  bar.querySelector(".art").dataset.art = disc.art;
  bar.querySelector("b").textContent = disc.name;
  bar.querySelector("span").textContent = disc.by;
});
