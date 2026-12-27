const pad = document.querySelector("#pad");
const out = document.querySelector("#out");

function measure() {
  const box = pad.getBoundingClientRect();
  out.textContent = "Boîte à l’écran : "
    + Math.round(box.width) + " × "
    + Math.round(box.height);
}

let angle = 0;
document.querySelector("#turn").onclick = () => {
  angle += 15;
  pad.style.transform =
    new DOMMatrix().rotate(angle).toString();
  measure();
};
measure();
