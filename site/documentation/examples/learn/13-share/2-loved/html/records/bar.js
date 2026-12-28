import { discs, follow, isLoved, love, playing }
  from "./music.js";

const bar = document.querySelector(".bar");
const heart = bar.querySelector(".heart");

follow(() => {
  const disc = discs[playing() - 1];
  bar.querySelector(".art").dataset.art = disc.art;
  bar.querySelector("b").textContent = disc.name;
  bar.querySelector("span").textContent = disc.by;
  heart.setAttribute("aria-pressed", isLoved(disc.id));
});
heart.addEventListener("click", () => love(playing()));
