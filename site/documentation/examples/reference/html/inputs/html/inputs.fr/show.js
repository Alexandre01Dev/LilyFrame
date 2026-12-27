const form = document.querySelector('#all');
const out = document.querySelector('#out');

form.addEventListener('input', (event) => {
  const field = event.target;
  out.value = field.type + ': ' + field.value;
});
form.addEventListener('submit', (event) => {
  event.preventDefault();
  out.value = 'Le formulaire est parti.';
});
