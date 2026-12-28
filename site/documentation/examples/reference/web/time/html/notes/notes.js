const clock = document.querySelector("#clock");
const frog = document.querySelector("#frog");
const text = document.querySelector("#text");
const saved = document.querySelector("#saved");
const start = performance.now();

function seconds() {
  const passed = (performance.now() - start) / 1000;
  clock.textContent =
    Math.floor(passed) + " s since the page opened";
}
setInterval(seconds, 1000);
seconds();

function move(now) {
  const x = 50 + 50 * Math.sin(now / 900);
  frog.style.left = x + "%";
  requestAnimationFrame(move);
}
requestAnimationFrame(move);

let waiting;
text.addEventListener("input", () => {
  clearTimeout(waiting);
  waiting = setTimeout(() => {
    saved.textContent = "Saved.";
  }, 600);
});
