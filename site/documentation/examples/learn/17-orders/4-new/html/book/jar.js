import { flavours, follow, toMake } from "./orders.js";

const shelf = document.querySelector(".shelf");

export const dots = (jars) => jars.map((count, kind) =>
  `<i data-kind="${kind}"></i>`.repeat(count)).join("");

function addJar(name, kind) {
  const jar = document.createElement("div");
  jar.className = "jar";
  jar.dataset.kind = kind;
  jar.innerHTML = `<svg viewBox="0 0 60 70" aria-hidden="true">
      <path d="M30 70V0" stroke-width="60"/>
    </svg>
    <b></b>
    <span>${name}</span>`;
  shelf.append(jar);
  follow(() => {
    const count = toMake(kind);
    jar.querySelector("path")
      .setAttribute("stroke-dasharray", `${count * 7} 90`);
    jar.querySelector("b").textContent = count;
  });
}

flavours.forEach(addJar);
