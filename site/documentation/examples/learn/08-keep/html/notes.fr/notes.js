const $ = (id) => document.getElementById(id);
let fs;      // ce que l’application peut faire des fichiers, donné une fois
let folder;  // où sont les notes

function list() {
  document.querySelectorAll('#saved button').forEach((old) => old.remove());
  const names = fs.readdir(folder).map(([name]) => name).filter((name) => !name.startsWith('.'));
  for (const name of names.sort()) {
    const button = document.createElement('button');
    button.textContent = name;
    button.addEventListener('click', () => open(name));
    $('saved').append(button);
  }
}

function open(name) {
  $('name').value = name;
  $('text').value = new TextDecoder().decode(fs.readFile(`${folder}/${name}`));
}

function save() {
  fs.writeFile(`${folder}/${$('name').value}`, new TextEncoder().encode($('text').value));
  list();
}

// Le texte revient au prochain démarrage. Il est gardé quand rien n’a été tapé depuis une demi-seconde.
function keep() {
  const draft = `${folder}/.draft`;
  let timer = 0;
  try { $('text').value = new TextDecoder().decode(fs.readFile(draft)); }
  catch { /* le premier démarrage : rien n’est encore gardé */ }
  $('text').addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(() => fs.writeFile(draft, new TextEncoder().encode($('text').value)), 500);
  });
}

addEventListener('load', () => {
  fs = window.lilyframe.fs;
  folder = `${fs.home()}/PondNotes`;
  $('save').addEventListener('click', save);
  list();
  keep();
});
