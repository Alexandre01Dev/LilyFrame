const said = document.querySelector('[role=status]');
document.querySelector('button').onclick = () => {
  said.textContent = 'Enregistré.';
};
