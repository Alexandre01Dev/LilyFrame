process.on('message', (name) => {
  process.send('Bonjour ' + name);
});
process.stdin.on('data', (data) => {
  process.stdout.write('Vous avez écrit ' + data);
});
process.stdin.on('end', () => process.exit(0));
