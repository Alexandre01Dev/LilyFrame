const lily = window.lilyframe;
const state = document.getElementById('state');

function newNote() {
  state.textContent = 'Une nouvelle note.';
}
document.getElementById('new').onclick = newNote;

if (lily?.menu) {
  lily.menu.onClick((id) => {
    state.textContent = 'Choisi : ' + id;
  });
  lily.menu.setApplicationMenu([
    { role: 'appMenu' },
    { label: 'Carnet', submenu: [
      { label: 'Nouvelle note', accelerator: 'CmdOrCtrl+N',
        click: newNote },
      { type: 'separator' },
      { label: 'Épinglée', type: 'checkbox', id: 'pinned' },
    ] },
    { role: 'editMenu' },
  ]);
}
