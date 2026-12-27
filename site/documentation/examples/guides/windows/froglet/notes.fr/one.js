// L’adresse porte ce que la première fenêtre transmet.
const asked = new URLSearchParams(location.search);
document.querySelector('p').textContent =
    asked.get('name') ?? 'Sans nom.';
