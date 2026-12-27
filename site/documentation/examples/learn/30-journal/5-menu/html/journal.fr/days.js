// La première ligne, pour la liste.
export const title = (day) =>
  day.text.split("\n")[0] || "Une page vide";

export const words = (text) =>
  text.split(/\s+/).filter(Boolean).length;

// Si un jour contient ce que l’on cherche.
export const holds = (day, search) =>
  day.text.toLowerCase().includes(search.toLowerCase());

// Un fichier a l’eau sur sa première ligne, puis le texte.
export const toFile = (day) => `${day.water}\n${day.text}`;
export function fromFile(number, file) {
  const at = file.indexOf("\n");
  return { number, water: file.slice(0, at),
    text: file.slice(at + 1) };
}

// Ce que le journal contient la première fois.
export const welcome = () => [
  { number: 1, water: "sun",
    text: "Bienvenue dans votre journal.\n\n" +
    "Écrivez ce que vous avez vu, entendu ou pensé. " +
    "Il se garde tout seul, dès que vous vous arrêtez." },
  { number: 2, water: "rain",
    text: "Les gouttes disent comment était la journée.\n\n" +
    "Ce jour-là, il a plu. " +
    "Appuyez sur une autre, et la page change." },
  { number: 3, water: "calm",
    text: "Rien ne se perd.\n\n" +
    "Cherchez un mot, par exemple plu. " +
    "Seuls les jours qui le contiennent restent." },
];
