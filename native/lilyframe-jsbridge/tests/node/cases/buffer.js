// Buffer's base64, hex and UTF-8 round trips.
const b = Buffer.from('ZXhwb3J0IGNvbnN0IHYgPSA0MSArIDE7', 'base64');
console.log(b.length, JSON.stringify(b.toString('utf8')), JSON.stringify(b.toString()), b.toString('hex'));
console.log(JSON.stringify(Buffer.from('aGk=', 'base64').toString('utf8')));
