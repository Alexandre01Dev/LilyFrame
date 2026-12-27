const lily = window.lilyframe;
const list = document.getElementById('list');

function say(line) {
  const item = document.createElement('li');
  item.textContent = line;
  list.append(item);
}

const hello = lily.plugins.hello;
say(hello.call('greet', 'Mint'));
say(hello.json('info').name);
hello.onEvent((event) => say('Évènement : ' + event.ticks));
hello.call('tick');
