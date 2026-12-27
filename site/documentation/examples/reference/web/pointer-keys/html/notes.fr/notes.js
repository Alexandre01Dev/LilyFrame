const pad = document.querySelector("#pad");
const dot = document.querySelector("#dot");
const out = document.querySelector("#out");

pad.addEventListener("pointerdown", (event) => {
  const box = pad.getBoundingClientRect();
  const x = Math.round(event.clientX - box.left);
  const y = Math.round(event.clientY - box.top);
  dot.style.left = x + "px";
  dot.style.top = y + "px";
  out.textContent = event.pointerType
    + " en " + x + ", " + y;
});

pad.addEventListener("keydown", (event) => {
  out.textContent = "touche " + event.key;
});
