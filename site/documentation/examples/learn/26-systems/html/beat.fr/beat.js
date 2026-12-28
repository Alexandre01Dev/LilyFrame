const find = (name) => document.querySelector(name);
let tempo = 72;
let timer = 0;

function draw() {
  find(".tempo b").textContent = tempo;
  find(".go").textContent = timer ? "Arrêter" : "Démarrer";
}
function start() {
  timer = setInterval(
    () => find(".arm").classList.toggle("left"), 60000 / tempo);
}
function stop() {
  clearInterval(timer);
  timer = 0;
}
function press() {
  if (timer) stop(); else start();
  draw();
}
function change(by) {
  tempo = Math.min(208, Math.max(40, tempo + by));
  if (timer) { stop(); start(); }
  draw();
}

find(".dial").addEventListener("click", press);
find(".go").addEventListener("click", press);
for (const one of document.querySelectorAll("[value]")) {
  one.addEventListener("click", () => change(Number(one.value)));
}
addEventListener("keydown", (e) => {
  if (e.key === "ArrowUp") change(4);
  if (e.key === "ArrowDown") change(-4);
  if (e.key === " ") { e.preventDefault(); press(); }
});
draw();
