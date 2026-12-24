const text = document.getElementById('text');
const count = document.getElementById('count');

text.addEventListener('input', () => {
  const words = text.value.split(/\s+/).filter(Boolean).length;
  count.textContent = words === 1 ? '1 word' : `${words} words`;
});
