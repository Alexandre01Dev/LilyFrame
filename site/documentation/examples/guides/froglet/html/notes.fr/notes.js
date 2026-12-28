let tasks = [{ name: 'Arroser les nénuphars', done: false }];
const input = document.querySelector('input');

function show() {
  const left = tasks.filter((t) => !t.done).length;
  document.querySelector('h1').textContent =
      left + ' à faire';
  document.querySelector('ul').replaceChildren(...tasks.map((t) => {
    const line = document.createElement('li');
    line.textContent = t.name;
    line.className = t.done ? 'done' : '';
    line.onclick = () => { t.done = !t.done; show(); };
    return line;
  }));
}

document.querySelector('button').onclick = () => {
  if (input.value === '') return;
  tasks.push({ name: input.value, done: false });
  show();
};
show();
