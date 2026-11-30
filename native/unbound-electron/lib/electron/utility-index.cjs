'use strict';
// The `electron` module of a utility process (utility-child.cjs): what Electron gives one. register.cjs makes the
// module an `import` gets from its keys.

const electron = {};
const modules = {
  MessageChannelMain: () => require('./ports.cjs').MessageChannelMain,
  MessagePortMain: () => require('./ports.cjs').MessagePortMain,
  net: () => require('./system.cjs').net,
  systemPreferences: () => require('./system.cjs').systemPreferences,
};
for (const [name, load] of Object.entries(modules)) {
  let value;
  let loaded = false;
  Object.defineProperty(electron, name, {
    enumerable: true,
    get() {
      if (!loaded) {
        value = load();
        loaded = true;
      }
      return value;
    },
  });
}
module.exports = electron;
