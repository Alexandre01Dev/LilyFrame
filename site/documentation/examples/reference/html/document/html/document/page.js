const about = document.querySelector('#about');
const say = document.querySelector('#say');

function tell() {
  about.textContent = 'Title: ' + document.title
    + ', language: ' + say.lang;
}

say.lang = 'en';
document.querySelector('#swap').onclick = () => {
  say.lang = say.lang === 'fr' ? 'en' : 'fr';
  tell();
};
tell();
