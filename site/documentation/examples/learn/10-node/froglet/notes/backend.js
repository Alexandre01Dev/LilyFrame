const crypto = require('node:crypto');

// Your Node code, as it is: nothing in it knows LilyFrame.
process.on('message', (text) => {
  process.send(crypto.createHash('sha256').update(text).digest('hex'));
});

process.send(`Node ${process.version}`);
