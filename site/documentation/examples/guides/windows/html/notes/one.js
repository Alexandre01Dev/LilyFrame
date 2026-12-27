// The address carries what the first window hands over.
const asked = new URLSearchParams(location.search);
document.querySelector('p').textContent =
    asked.get('name') ?? 'No name.';
