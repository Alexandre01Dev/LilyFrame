const find = (name) => document.querySelector(name);
const player = find(".away");
const record = find(".record");
const words = find(".quiet");
let playing = false;

find("button").addEventListener("click", (event) => {
  playing = !playing;
  player.className = "out";
  record.className = playing ? "turning" : "record";
  words.className = playing ? "now" : "quiet";
  event.target.textContent = playing ? "Pause" : "Écouter";
});
