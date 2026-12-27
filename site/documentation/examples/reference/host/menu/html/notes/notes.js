const lily = window.lilyframe;
const state = document.getElementById('state');

function newNote() {
  state.textContent = 'A new note.';
}
document.getElementById('new').onclick = newNote;

if (lily?.menu) {
  lily.menu.onClick((id) => {
    state.textContent = 'Chosen: ' + id;
  });
  lily.menu.setApplicationMenu([
    { role: 'appMenu' },
    { label: 'Notes', submenu: [
      { label: 'New note', accelerator: 'CmdOrCtrl+N',
        click: newNote },
      { type: 'separator' },
      { label: 'Pinned', type: 'checkbox', id: 'pinned' },
    ] },
    { role: 'editMenu' },
  ]);
}
