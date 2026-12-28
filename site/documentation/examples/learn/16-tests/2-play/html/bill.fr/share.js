// Ce que chacun paie, en centimes.
export function share(cents, friends) {
  const parts = [];
  for (let i = 0; i < friends; i++) {
    parts.push(Math.floor(cents / friends));
  }
  return parts;
}

// En centimes : 1050 s’écrit 10.50.
export function money(cents) {
  return (cents / 100).toFixed(2);
}

// Le nombre entier qui commence un texte.
export function whole(text) {
  return parseInt(text) || 0;
}
