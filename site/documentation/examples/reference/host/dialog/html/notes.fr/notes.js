const lily = window.lilyframe;
const text = document.getElementById('text');
const state = document.getElementById('state');
const nameOf = (path) => path.split('/').pop();

document.getElementById('open').onclick = async () => {
  const answer = await lily.dialog.showOpenDialog({
    title: 'Ouvrir une note',
    buttonLabel: 'Ouvrir',
    properties: ['openFile'],
  });
  if (answer.canceled) {
    state.textContent = 'Rien de choisi.';
    return;
  }
  const path = answer.filePaths[0];
  const bytes = lily.fs.readFile(path);
  text.value = new TextDecoder().decode(bytes);
  state.textContent = 'Ouvert : ' + nameOf(path);
};

document.getElementById('save').onclick = async () => {
  const answer = await lily.dialog.showSaveDialog({
    title: 'Enregistrer la note',
    defaultPath: 'note.txt',
  });
  if (answer.canceled) {
    state.textContent = 'Rien de choisi.';
    return;
  }
  lily.fs.writeFile(answer.filePath,
    new TextEncoder().encode(text.value));
  state.textContent = 'Enregistré : ' + nameOf(answer.filePath);
};
