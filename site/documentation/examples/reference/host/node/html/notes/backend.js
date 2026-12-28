process.on('message', (name) => {
  process.send('Hello ' + name);
});
process.stdin.on('data', (data) => {
  process.stdout.write('You wrote ' + data);
});
process.stdin.on('end', () => process.exit(0));
