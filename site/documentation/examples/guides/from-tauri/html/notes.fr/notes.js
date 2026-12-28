// La commande en Rust devient une fonction de la page.
function greet(name) {
  return `Bonjour, ${name}.`;
}

const name = document.querySelector('input');
document.querySelector('button').onclick = () => {
  document.querySelector('[role=status]').textContent =
      greet(name.value);
};
