
const shelf = document.querySelector(".shelf");
const names = ["Cerise", "Abricot", "Prune", "Poire"];

function addJar(name, kind) {
  let count = kind + 1;
  const jar = document.createElement("button");
  jar.className = "jar";
  jar.dataset.kind = kind;
  jar.innerHTML = `<svg viewBox="0 0 60 70" aria-hidden="true">
      <path d="M30 70V0" stroke-width="60"/>
    </svg>
    <b></b>
    <span>${name}</span>`;
  shelf.append(jar);
  const draw = () => {
    jar.querySelector("path")
      .setAttribute("stroke-dasharray", `${count * 7} 90`);
    jar.querySelector("b").textContent = count;
  };
  jar.addEventListener("click", () => {
    count += 1;
    draw();
  });
  draw();
}

names.forEach(addJar);
