const note = document.querySelector("#note");
const out = document.querySelector("#out");
const dark =
  matchMedia("(prefers-color-scheme: dark)");

function tell() {
  const size = getComputedStyle(note).fontSize;
  out.textContent = size + ", "
    + (dark.matches ? "nuit" : "jour");
}

let size = 16;
document.querySelector("#bigger").onclick = () => {
  size += 2;
  note.style.fontSize = size + "px";
  tell();
};

document.querySelector("#colour").onclick = () => {
  note.style.setProperty("--edge", "#d9822b");
};

dark.addEventListener("change", tell);
tell();
