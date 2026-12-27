const find = (name) => document.querySelector(name);
const player = find(".away");
const record = find(".record");
let playing = false;

find("button").addEventListener("click", (event) => {
  playing = !playing;
  player.className = "out";
  record.className = playing ? "turning" : "record";
  event.target.textContent = playing ? "Pause" : "Écouter";
});
