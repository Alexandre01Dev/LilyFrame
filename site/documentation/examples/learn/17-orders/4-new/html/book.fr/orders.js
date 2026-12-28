export const flavours = ["Cerise", "Abricot", "Prune", "Poire"];

// jars a un nombre par parfum, dans l’ordre de flavours.
let orders = [
  { id: 1, name: "Mint", jars: [2, 0, 1, 0], step: 0 },
  { id: 2, name: "Moss", jars: [0, 3, 0, 1], step: 0 },
  { id: 3, name: "Dew", jars: [1, 0, 2, 2], step: 0 },
];
const screens = [];

export const all = () => orders;

// Dessine maintenant, et après chaque changement.
export function follow(draw) {
  screens.push(draw);
  draw();
}
export function setOrders(more) {
  orders = more;
  for (const draw of screens) draw();
}

// Les pots de ce parfum qui restent à faire.
export function toMake(kind) {
  return orders.filter((one) => one.step === 0)
    .reduce((sum, one) => sum + one.jars[kind], 0);
}

// À faire, puis prêt, puis donné.
export function advance(id) {
  setOrders(orders.map((one) =>
    one.id === id ? { ...one, step: one.step + 1 } : one));
}

export function add(name, jars) {
  const id = orders.length + 1;
  setOrders([...orders, { id, name, jars, step: 0 }]);
}
