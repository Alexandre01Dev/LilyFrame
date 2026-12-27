document.querySelector('input').addEventListener('input', (event) => {
  const word = event.target.value.toLowerCase();
  for (const note of document.querySelectorAll('li')) {
    note.hidden = !note.textContent.toLowerCase().includes(word);
  }
});
