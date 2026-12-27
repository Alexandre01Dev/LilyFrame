export const flavours = ["Cherry", "Apricot", "Plum", "Pear"];

// jars holds a number for each flavour, in the order of names.
let orders = [
  { id: 1, name: "Mint", jars: [2, 0, 1, 0], step: 0 },
  { id: 2, name: "Moss", jars: [0, 3, 0, 1], step: 0 },
  { id: 3, name: "Dew", jars: [1, 0, 2, 2], step: 0 },
];
const screens = [];

export const all = () => orders;

// Draws now, and after each change.
export function follow(draw) {
  screens.push(draw);
  draw();
}
export function setOrders(more) {
  orders = more;
  for (const draw of screens) draw();
}

// The jars of this flavour that are still to make.
export function toMake(kind) {
  return orders.filter((one) => one.step === 0)
    .reduce((sum, one) => sum + one.jars[kind], 0);
}

// To make, then ready, then given.
export function advance(id) {
  setOrders(orders.map((one) =>
    one.id === id ? { ...one, step: one.step + 1 } : one));
}

export function add(name, jars) {
  const id = orders.length + 1;
  setOrders([...orders, { id, name, jars, step: 0 }]);
}
