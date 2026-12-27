// The first line, for the list.
export const title = (day) =>
  day.text.split("\n")[0] || "An empty page";

export const words = (text) =>
  text.split(/\s+/).filter(Boolean).length;

// Whether a day holds what one looks for.
export const holds = (day, search) =>
  day.text.toLowerCase().includes(search.toLowerCase());

// A file holds the water on its first line, then the text.
export const toFile = (day) => `${day.water}\n${day.text}`;
export function fromFile(number, file) {
  const at = file.indexOf("\n");
  return { number, water: file.slice(0, at),
    text: file.slice(at + 1) };
}

// What the journal holds the first time.
export const welcome = () => [
  { number: 1, water: "sun",
    text: "Welcome to your journal.\n\n" +
    "Write what you have seen, heard or thought. " +
    "It is kept by itself, a moment after you stop." },
  { number: 2, water: "rain",
    text: "The drops say how the day was.\n\n" +
    "On this one it rained. " +
    "Press another drop, and the page changes." },
  { number: 3, water: "calm",
    text: "Nothing is lost.\n\n" +
    "Look for a word, such as rained. " +
    "Only the days that hold it stay in the list." },
];
