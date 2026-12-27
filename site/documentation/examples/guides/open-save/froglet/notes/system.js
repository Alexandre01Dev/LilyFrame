// What the screen asks of the system, and what it answers: the name, then the text.
const nameOf = (path) => path.split(/[\\/]/).pop();

addEventListener('load', () => {
  const { dialog, fs } = window.lilyframe;

  async function open() {
    const { canceled, filePaths: [path] } = await dialog.showOpenDialog({ properties: ['openFile'] });
    if (!canceled) postMessage(`${nameOf(path)}\n${new TextDecoder().decode(fs.readFile(path))}`);
  }

  async function save(text) {
    const { canceled, filePath } = await dialog.showSaveDialog({ defaultPath: 'note.txt' });
    if (canceled) return;
    fs.writeFile(filePath, new TextEncoder().encode(text));
    postMessage(`${nameOf(filePath)}\n${text}`);
  }

  window.froglet = { send: (what, text) => (what === 'open' ? open() : save(text)) };
});
