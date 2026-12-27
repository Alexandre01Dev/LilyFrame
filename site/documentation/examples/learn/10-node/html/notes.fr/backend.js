const crypto = require('node:crypto');

// Votre code Node, tel qu’il est : rien n’y parle de LilyFrame.
process.on('message', (text) => {
  process.send(crypto.createHash('sha256').update(text).digest('hex'));
});

process.send(`Node ${process.version}`);
