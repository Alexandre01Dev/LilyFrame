import { fromFile, toFile, welcome } from "./days.js";

// In a page of the web, a journal lasts as long as the page.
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

// The files 1.txt, 2.txt… until one is missing.
export function all() {
  if (!fs) return welcome();
  if (!read(1)) welcome().forEach(write);
  const days = [];
  for (let day = read(1); day; day = read(days.length + 1)) {
    days.push(day);
  }
  return days;
}
