// What each one pays, in cents.
export function share(cents, friends) {
  const parts = [];
  for (let i = 0; i < friends; i++) {
    // The cents that are left go to the first ones.
    const more = i < cents % friends ? 1 : 0;
    parts.push(Math.floor(cents / friends) + more);
  }
  return parts;
}

// In cents: 1050 is written 10.50.
export function money(cents) {
  return (cents / 100).toFixed(2);
}

// The whole number that starts a text.
export function whole(text) {
  return parseInt(text) || 0;
}
