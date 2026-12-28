const $ = (id) => document.getElementById(id);
let fs;      // ce que l’application peut faire des fichiers, donné une fois
let folder;  // où sont les notes

function list() {
  document.querySelectorAll('#saved button').forEach((old) => old.remove());
  for (const [name] of fs.readdir(folder).sort()) {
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

addEventListener('load', () => {
  fs = window.lilyframe.fs;
  folder = `${fs.home()}/PondNotes`;
  $('save').addEventListener('click', save);
  list();
});
