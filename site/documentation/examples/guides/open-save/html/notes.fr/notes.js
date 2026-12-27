const $ = (id) => document.getElementById(id);

const nameOf = (path) => path.split(/[\\/]/).pop();

addEventListener('load', () => {
  const { dialog, fs } = window.lilyframe;

  async function open() {
    const { canceled, filePaths: [path] } = await dialog.showOpenDialog({ properties: ['openFile'] });
    if (canceled) return;
    $('text').value = new TextDecoder().decode(fs.readFile(path));
    $('name').textContent = nameOf(path);
  }

  async function save() {
    const { canceled, filePath } = await dialog.showSaveDialog({ defaultPath: 'note.txt' });
    if (canceled) return;
    fs.writeFile(filePath, new TextEncoder().encode($('text').value));
    $('name').textContent = nameOf(filePath);
  }

  $('open').addEventListener('click', open);
  $('save').addEventListener('click', save);
});
