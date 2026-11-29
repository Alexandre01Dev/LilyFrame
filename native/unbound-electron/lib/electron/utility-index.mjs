// The `electron` module of a utility process for `import`.
import electron from './utility-index.cjs';

export default electron;
export const { MessageChannelMain, MessagePortMain, net, systemPreferences } = electron;
