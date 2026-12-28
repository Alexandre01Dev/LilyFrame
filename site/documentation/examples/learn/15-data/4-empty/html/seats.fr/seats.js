const screen = document.querySelector("section");
const places = document.querySelectorAll("nav button");
const cut = document.querySelector("input");
let file = "hall.json";

// Joue un serveur qui est loin.
const wait = (ms) => new Promise((go) => setTimeout(go, ms));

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

// Ce qui est là pendant que la réponse est en route.
const waiting = `<div class="room" aria-label="Les places arrivent">
  <i class="soon"></i><i class="soon"></i><i class="soon"></i>
</div>`;

const failed = `<div class="alone">
  <p>La bibliothèque n’a pas répondu.</p>
  <button>Réessayer</button>
</div>`;

const empty = `<div class="alone">
  <p>Le grenier est fermé.</p>
  <p>C’est Moss qui a la clé.</p>
</div>`;

async function ask(name) {
  file = name;
  for (const one of places) {
    one.setAttribute("aria-pressed", one.value === file);
  }
  screen.innerHTML = waiting;
  try {
    await wait(1500);
    const answer = await fetch(cut.checked ? "nowhere.json" : name, {
      signal: AbortSignal.timeout(5000),
    });
    if (!answer.ok) throw new Error(answer.status);
    const room = await answer.json();
    screen.innerHTML = room.hours.length ? ready(room) : empty;
  } catch {
    screen.innerHTML = failed;
    screen.querySelector("button").onclick = () => ask(file);
  }
}

for (const one of places) {
  one.addEventListener("click", () => ask(one.value));
}
ask(file);
