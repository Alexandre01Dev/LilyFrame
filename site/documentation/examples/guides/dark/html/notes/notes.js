const buttons = document.querySelectorAll('button');
for (const button of buttons) {
  button.addEventListener('click', () => {
    document.querySelector('main').dataset.look = button.value;
    for (const one of buttons) one.setAttribute('aria-pressed', one === button);
  });
}
