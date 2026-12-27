const ask = document.querySelector('#ask');
const out = document.querySelector('#out');

ask.addEventListener('close', () => {
  out.value = 'Réponse : ' + ask.returnValue;
});
