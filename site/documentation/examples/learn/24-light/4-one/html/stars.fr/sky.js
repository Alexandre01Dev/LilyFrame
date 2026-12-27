// Un catalogue inventé : les mêmes mille à chaque fois.
export function catalogue() {
  const names =
    ["Bouilloire", "Échelle", "Lampe", "Clé", "Louche"];
  return Array.from({ length: 1000 }, (_, i) => ({
    id: i, name: `${names[i % 5]} ${i + 1}`,
    far: 8 + i * 377 % 990, size: i * 31 % 4,
  }));
}
