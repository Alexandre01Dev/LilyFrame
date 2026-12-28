const lily = window.lilyframe;
const screen = document.getElementById('screen');

const shell = lily.pty.spawn({
  file: '/bin/sh',
  args: ['-c', 'printf "Name? "; read n; echo "Hello $n"'],
  cols: 60,
  rows: 10,
});
lily.pty.listen(shell.id,
  (text) => { screen.textContent += text; },
  (code) => { screen.textContent += 'End, code ' + code; });
setTimeout(() => lily.pty.write(shell.id, 'Lily\r'), 500);
