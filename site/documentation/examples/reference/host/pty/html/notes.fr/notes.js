const lily = window.lilyframe;
const screen = document.getElementById('screen');

const shell = lily.pty.spawn({
  file: '/bin/sh',
  args: ['-c', 'printf "Nom ? "; read n; echo "Bonjour $n"'],
  cols: 60,
  rows: 10,
});
lily.pty.listen(shell.id,
  (text) => { screen.textContent += text; },
  (code) => { screen.textContent += 'Fin, code ' + code; });
setTimeout(() => lily.pty.write(shell.id, 'Lily\r'), 500);
