// The event loop's phases, fs, path, util and Buffer: what every program starts with.
const fs = require('fs'), path = require('path'), os = require('os'), util = require('util');
console.log('hello', 1 + 1, { a: [1, 2, { b: 'x' }] }, process.platform, typeof Buffer);
console.log(path.join('/a', 'b', '../c'), fs.existsSync(__filename), os.homedir().length > 0);
setTimeout(() => console.log('timer'), 10);
setImmediate(() => console.log('immediate'));
process.nextTick(() => console.log('tick'));
Promise.resolve().then(() => console.log('micro')).catch((e) => console.error(e));
fs.readFile(__filename, 'utf8', (e, t) => console.log('readFile', e, t.length > 10));
console.log(util.format('%s=%d %j', 'x', 42, { y: 1 }), Buffer.from('héllo').toString('base64'));
