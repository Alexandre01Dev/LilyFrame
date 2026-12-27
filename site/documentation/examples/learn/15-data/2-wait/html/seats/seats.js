const screen = document.querySelector("section");
const places = document.querySelectorAll("nav button");
let file = "hall.json";

// Plays a server that is far away.
const wait = (ms) => new Promise((go) => setTimeout(go, ms));

// The free seats of the day, every two hours from 8.
function curve(hours) {
  const line = hours.map((count, i) =>
    `${i ? "L" : "M"}${i * 50 + 10} ${100 - count * 5}`).join("");
  return `<svg class="curve" viewBox="0 0 320 126"
    aria-hidden="true">
    <path class="ground" d="${line}V104H10Z"/>
    <path class="line" d="${line}"/>
    <text x="10" y="122">8h</text>
    <text x="110" y="122">12h</text>
    <text x="210" y="122">16h</text>
    <text x="310" y="122">20h</text>
  </svg>`;
}

const ready = (room) => `<div class="room">
  <p class="free">${room.free}</p>
  <p>free seats</p>
  <p>${room.words}</p>
  ${curve(room.hours)}
</div>`;

// What stands there while the answer is on its way.
const waiting = `<div class="room" aria-label="The seats are coming">
  <i class="soon"></i><i class="soon"></i><i class="soon"></i>
</div>`;

async function ask(name) {
  file = name;
  for (const one of places) {
    one.setAttribute("aria-pressed", one.value === file);
  }
  screen.innerHTML = waiting;
  await wait(1500);
  const answer = await fetch(file);
  screen.innerHTML = ready(await answer.json());
}

for (const one of places) {
  one.addEventListener("click", () => ask(one.value));
}
ask(file);
