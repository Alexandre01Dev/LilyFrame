const form = document.querySelector('#order');
const out = document.querySelector('#out');

form.addEventListener('submit', (event) => {
  event.preventDefault();
  const data = new FormData(form);
  if (!data.get('name').trim()) {
    out.value = 'Write your name first.';
    return;
  }
  out.value = new URLSearchParams(data).toString();
});
