document.querySelector('select').addEventListener('change', (event) => {
  document.querySelector('main').dataset.look = event.target.value;
});
