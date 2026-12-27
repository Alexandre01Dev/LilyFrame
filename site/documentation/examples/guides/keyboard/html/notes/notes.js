const lines = [...document.querySelectorAll('li button')];
const open = document.querySelector('[role=status]');
let at = 0;   // The line that has the arrows.

function move(to) {
  at = (to + lines.length) % lines.length;
  lines[at].focus();
}

addEventListener('keydown', (event) => {
  if (event.key === 'ArrowDown') {
    event.preventDefault();
    move(at + 1);
  }
  if (event.key === 'ArrowUp') {
    event.preventDefault();
    move(at - 1);
  }
  if (event.key === 'Escape') {
    open.textContent = 'No note is open.';
  }
});

lines.forEach((line, i) => {
  line.onclick = () => {
    at = i;
    open.textContent = line.textContent;
  };
});
