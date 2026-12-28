const lily = window.lilyframe;

function keep(note) {
  if (!lily?.fs) return 'Start with --grant fs.';
  const path = lily.fs.home() + '/PondNotes/note.txt';
  lily.fs.writeFile(path, new TextEncoder().encode(note));
  return 'Saved in PondNotes.';
}

globalThis.froglet = {
  send(channel, text) {
    if (channel !== 'keep') return;
    document.dispatchEvent(
      new MessageEvent('kept', { data: keep(text) }));
  },
};
