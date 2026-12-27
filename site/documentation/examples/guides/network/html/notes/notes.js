const address = 'https://en.wikipedia.org/api/rest_v1/page/summary/Nymphaea';

document.querySelector('button').addEventListener('click', async () => {
  const p = document.querySelector('p');
  try {
    const answer = await fetch(address);
    const page = await answer.json();
    p.textContent = page.extract;
  } catch (error) {
    p.textContent = error;
  }
});
