for (const button of document.querySelectorAll('button')) {
  button.addEventListener('click', () => {
    const pad = button.previousSibling.textContent.trim();
    document.querySelector('footer').textContent = `Le vôtre : ${pad}`;
  });
}
