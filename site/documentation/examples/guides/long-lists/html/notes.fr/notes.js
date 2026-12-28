const list = document.querySelector('.list');
const all = document.querySelector('.all');
const total = 10000;
const height = 28;   // Une ligne, en pixels.
all.style.height = total * height + 'px';

function show() {
  const first = Math.floor(list.scrollTop / height);
  const lines = [];
  for (let i = first; i < first + 10 && i < total; i++) {
    const line = document.createElement('p');
    line.className = 'line';
    line.style.top = i * height + 'px';
    line.textContent = 'Note ' + (i + 1);
    lines.push(line);
  }
  all.replaceChildren(...lines);
}
list.addEventListener('scroll', show);
show();
