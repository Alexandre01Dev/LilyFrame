// Code that reads its stack skips the runtime's frames as it skips Node's: their file names start with node:.
function frames() { return new Error('x').stack.split('\n').slice(1).map((l) => l.trim()); }
setTimeout(() => {
  const f = frames();
  console.log(f[0].startsWith('at frames ('), f[1].includes('stack.js'), f.slice(2).every((l) => /\(node:|^at node:/.test(l)));
}, 0);
