const said = document.querySelector('[role=status]');
document.querySelector('button').onclick = () => {
  navigator.clipboard.writeText('pond@example.com').then(
    () => { said.textContent = 'Copié.'; },
    () => { said.textContent = 'Refusé.'; });
};
