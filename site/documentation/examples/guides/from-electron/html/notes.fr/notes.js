// Le rôle du preload et du processus principal.
const lily = window.lilyframe;

document.querySelector('button').onclick = async () => {
  const chosen = await lily.dialog.showOpenDialog({
    defaultPath: lily.fs.home() + '/PondNotes',
  });
  if (chosen.canceled) return;
  const bytes = lily.fs.readFile(chosen.filePaths[0]);
  document.querySelector('textarea').value =
    new TextDecoder().decode(bytes);
};
