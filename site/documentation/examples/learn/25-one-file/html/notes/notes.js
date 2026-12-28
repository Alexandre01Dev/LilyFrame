const $ = (id) => document.getElementById(id);
let fs;      // what the application may do with files, given once
let folder;  // where the notes are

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

// The text comes back at the next start. It is kept once nothing has been typed for half a second.
function keep() {
  const draft = `${folder}/.draft`;
  let timer = 0;
  try { $('text').value = new TextDecoder().decode(fs.readFile(draft)); }
  catch { /* the first start: nothing was kept yet */ }
  $('text').addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(() => fs.writeFile(draft, new TextEncoder().encode($('text').value)), 500);
  });
}

function fresh() {
  $('name').value = `note-${document.querySelectorAll('#saved button').length + 1}.txt`;
  $('text').value = '';
}

// The menu bar of the system. Only macOS has one: elsewhere, the button does the work.
function setMenu(menu) {
  menu?.setApplicationMenu([
    { role: 'appMenu' },
    { label: 'Note', submenu: [
      { label: 'New', accelerator: 'CmdOrCtrl+N', click: fresh },
      { label: 'Save', accelerator: 'CmdOrCtrl+S', click: save },
      { type: 'separator' },
      { role: 'close' },
    ] },
    { role: 'editMenu' },
    { role: 'windowMenu' },
  ]);
}

addEventListener('load', () => {
  const { lilyframe } = window;  // LilyFrame gives it once
  fs = lilyframe.fs;
  folder = `${fs.home()}/PondNotes`;
  $('save').addEventListener('click', save);
  list();
  keep();
  setMenu(lilyframe.menu);
});
