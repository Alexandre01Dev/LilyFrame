// A catalogue that we make up: the same thousand each time.
export function catalogue() {
  const names =
    ["Kettle", "Ladder", "Lantern", "Key", "Spoon"];
  return Array.from({ length: 1000 }, (_, i) => ({
    id: i, name: `${names[i % 5]} ${i + 1}`,
    far: 8 + i * 377 % 990, size: i * 31 % 4,
  }));
}
