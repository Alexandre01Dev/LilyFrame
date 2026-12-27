const said = document.querySelector('[role=status]');
document.querySelector('button').onclick = () => {
  navigator.clipboard.writeText('pond@example.com').then(
    () => { said.textContent = 'Copied.'; },
    () => { said.textContent = 'Not allowed.'; });
};
