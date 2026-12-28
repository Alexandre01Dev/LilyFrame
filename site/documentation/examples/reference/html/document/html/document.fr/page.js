const about = document.querySelector('#about');
const say = document.querySelector('#say');

function tell() {
  about.textContent = 'Titre : ' + document.title
    + ', langue : ' + say.lang;
}

say.lang = 'fr';
document.querySelector('#swap').onclick = () => {
  say.lang = say.lang === 'fr' ? 'en' : 'fr';
  tell();
};
tell();
