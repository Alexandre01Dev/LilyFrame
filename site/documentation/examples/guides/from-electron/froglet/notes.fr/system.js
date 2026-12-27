// Le rôle du preload : la page demande, le système répond.
const lily = window.lilyframe;

window.froglet = {
  async send() {
    const chosen = await lily.dialog.showOpenDialog({
      defaultPath: lily.fs.home() + '/PondNotes',
    });
    if (chosen.canceled) return;
    const bytes = lily.fs.readFile(chosen.filePaths[0]);
    const text = new TextDecoder().decode(bytes);
    document.dispatchEvent(
        new MessageEvent('note', { data: text }));
  },
};
