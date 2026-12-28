const about = document.querySelector('#about');

for (const a of document.links) {
  a.addEventListener('pointerenter', () => {
    about.textContent = a.protocol + ' | '
      + a.hostname + ' | ' + a.hash + a.search;
  });
}
