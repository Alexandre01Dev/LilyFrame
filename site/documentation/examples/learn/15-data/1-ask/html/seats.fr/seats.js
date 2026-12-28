const screen = document.querySelector("section");

// Les places libres du jour, toutes les deux heures dès 8 h.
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
  <p>places libres</p>
  <p>${room.words}</p>
  ${curve(room.hours)}
</div>`;

async function ask(file) {
  const answer = await fetch(file);
  screen.innerHTML = ready(await answer.json());
}
ask("hall.json");
