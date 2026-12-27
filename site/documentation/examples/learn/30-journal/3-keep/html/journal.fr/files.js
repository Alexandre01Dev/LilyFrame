import { fromFile, toFile, welcome } from "./days.js";

// Dans une page du web, le journal dure autant que la page.
const fs = window.lilyframe?.fs;
const place = (number) =>
  `${fs.home()}/PondJournal/${number}.txt`;

export function write(day) {
  fs?.writeFile(place(day.number),
    new TextEncoder().encode(toFile(day)));
}

function read(number) {
  try {
    const bytes = fs.readFile(place(number));
    return fromFile(number, new TextDecoder().decode(bytes));
  } catch {
    return null;
  }
}

// Les fichiers 1.txt, 2.txt… jusqu’au premier qui manque.
export function all() {
  if (!fs) return welcome();
  if (!read(1)) welcome().forEach(write);
  const days = [];
  for (let day = read(1); day; day = read(days.length + 1)) {
    days.push(day);
  }
  return days;
}
