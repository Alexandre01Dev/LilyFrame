// What was a command in Rust is a function of the page.
function greet(name) {
  return `Hello, ${name}.`;
}

const name = document.querySelector('input');
document.querySelector('button').onclick = () => {
  document.querySelector('[role=status]').textContent =
      greet(name.value);
};
