const log = document.querySelector("#log");
const text = document.querySelector("#text");

function say(line) {
  const item = document.createElement("li");
  item.textContent = line;
  log.append(item);
}

const socket = new WebSocket("ws://127.0.0.1:8747/");
socket.onopen = () => say("Connecté");
socket.onmessage = (event) => {
  say("Reçu : " + event.data);
};
socket.onclose = (event) => say("Fermé : " + event.code);

document.querySelector("#form").onsubmit = (event) => {
  event.preventDefault();
  if (socket.readyState === WebSocket.OPEN) {
    socket.send(text.value);
  }
};
