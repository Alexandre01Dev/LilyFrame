// Ce que toute l’application partage.
const store = {
  playing: 1,
  loved: [2, 3],
};

export const discs = [
  { id: 1, name: "L’heure bleue", by: "Lily", art: "hour" },
  { id: 2, name: "Neuf lampes", by: "Dew", art: "lamps" },
  { id: 3, name: "Collines", by: "Moss", art: "hills" },
  { id: 4, name: "La pierre", by: "Moss", art: "stone" },
  { id: 5, name: "Pluie lente", by: "Mint", art: "rain" },
  { id: 6, name: "Encore", by: "Dew", art: "turn" },
];

const screens = [];

// Dessine maintenant, et après chaque changement.
export function follow(draw) {
  screens.push(draw);
  draw();
}

// Range une valeur, et prévient chaque écran.
function set(name, value) {
  store[name] = value;
  for (const draw of screens) draw();
}

export const playing = () => store.playing;
export const setPlaying = (id) => set("playing", id);

export const loved = () => store.loved;
export const isLoved = (id) => store.loved.includes(id);

// Aime un disque, ou ne l’aime plus.
export function love(id) {
  const now = store.loved.filter((one) => one !== id);
  if (!isLoved(id)) now.push(id);
  set("loved", now);
}
