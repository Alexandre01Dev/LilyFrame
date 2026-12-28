const lily = window.lilyframe;

function keep(note) {
  if (!lily?.fs) return 'Démarrez avec --grant fs.';
  const path = lily.fs.home() + '/PondNotes/note.txt';
  lily.fs.writeFile(path, new TextEncoder().encode(note));
  return 'Enregistré dans PondNotes.';
}

globalThis.froglet = {
  send(channel, text) {
    if (channel !== 'keep') return;
    document.dispatchEvent(
      new MessageEvent('kept', { data: keep(text) }));
  },
};
