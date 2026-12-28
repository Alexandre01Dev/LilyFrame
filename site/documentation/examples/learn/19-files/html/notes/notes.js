const $ = (id) => document.getElementById(id);
let fs;      // what the application may do with files, given once
let folder;  // where the notes are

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
