const words = {
  en: { title: 'Pond notes', add: 'Add a note',
        one: 'note', many: 'notes' },
  fr: { title: 'Carnet', add: 'Ajouter une note',
        one: 'note', many: 'notes' },
};
let language = document.documentElement.lang;
let count = 1;

function show() {
  const said = words[language];
  document.querySelector('main').lang = language;
  document.querySelector('h1').textContent = said.title;
  document.querySelector('p').textContent =
    count + ' ' + (count === 1 ? said.one : said.many);
  document.querySelector('#add').textContent = said.add;
  for (const button of document.querySelectorAll('[data-pick]')) {
    button.setAttribute('aria-pressed',
      button.dataset.pick === language);
  }
}
for (const button of document.querySelectorAll('[data-pick]')) {
  button.onclick = () => {
      language = button.dataset.pick;
      show();
  };
}
document.querySelector('#add').onclick = () => {
    count++;
    show();
};
show();
