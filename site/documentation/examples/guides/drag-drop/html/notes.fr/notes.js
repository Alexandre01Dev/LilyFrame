const list = document.querySelector('ul');
const step = 48;   // Une ligne et l’espace en dessous.
let held = null;
let y = 0;

list.addEventListener('pointerdown', (event) => {
  held = event.target.closest('li');
  held?.classList.add('held');
  y = event.clientY;
});

addEventListener('pointerup', (event) => {
  if (!held) return;
  const lines = [...list.children];
  const moved = Math.round((event.clientY - y) / step);
  let to = lines.indexOf(held) + moved;
  to = Math.max(0, Math.min(lines.length - 1, to));
  lines.splice(lines.indexOf(held), 1);
  lines.splice(to, 0, held);
  list.replaceChildren(...lines);
  held.classList.remove('held');
  held = null;
});
