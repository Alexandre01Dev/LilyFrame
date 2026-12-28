import { isLoved, playing, setPlaying } from "./music.js";

export function drawShelf(place, discs) {
  const shelf = document.createElement("ul");
  shelf.className = "shelf";
  for (const disc of discs) {
    const line = document.createElement("li");
    const on = playing() === disc.id;
    line.innerHTML = `<button aria-pressed="${on}">
      <i class="art" data-art="${disc.art}"></i>
      <b>${disc.name}</b>
      <span>${disc.by}${isLoved(disc.id) ? " ♥" : ""}</span>
    </button>`;
    const button = line.firstElementChild;
    button.addEventListener("click", () => setPlaying(disc.id));
    shelf.append(line);
  }
  place.replaceChildren(shelf);
}
