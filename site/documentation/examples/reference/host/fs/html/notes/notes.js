const lily = window.lilyframe;
const list = document.getElementById('list');

function say(line) {
  const item = document.createElement('li');
  item.textContent = line;
  list.append(item);
}

function show() {
  const folder = lily.fs.home() + '/PondNotes';
  const encoder = new TextEncoder();
  lily.fs.writeFile(folder + '/lily.txt',
    encoder.encode('Five lily pads.'));
  lily.fs.writeFile(folder + '/mint.txt',
    encoder.encode('Mint keeps the green one.'));

  for (const [name] of lily.fs.readdir(folder).sort()) {
    const bytes = lily.fs.readFile(folder + '/' + name);
    say(name + ': ' + new TextDecoder().decode(bytes));
  }
}

if (lily?.fs) show();
else say('Start with --grant fs.');
