// What the whole application shares.
const store = {
  playing: 1,
  loved: [2, 3],
};

export const discs = [
  { id: 1, name: "Blue Hour", by: "Lily", art: "hour" },
  { id: 2, name: "Nine Lamps", by: "Dew", art: "lamps" },
  { id: 3, name: "Low Hills", by: "Moss", art: "hills" },
  { id: 4, name: "Warm Stone", by: "Moss", art: "stone" },
  { id: 5, name: "Slow Rain", by: "Mint", art: "rain" },
  { id: 6, name: "Again", by: "Dew", art: "turn" },
];

const screens = [];

// Draws now, and after each change.
export function follow(draw) {
  screens.push(draw);
  draw();
}

// Puts a value in, and tells every screen.
function set(name, value) {
  store[name] = value;
  for (const draw of screens) draw();
}

export const playing = () => store.playing;
export const setPlaying = (id) => set("playing", id);

export const loved = () => store.loved;
export const isLoved = (id) => store.loved.includes(id);

// Loves a record, or no longer.
export function love(id) {
  const now = store.loved.filter((one) => one !== id);
  if (!isLoved(id)) now.push(id);
  set("loved", now);
}
