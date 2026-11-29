'use strict';
// Loads each native module VS Code's desktop needs into this Node (process.dlopen), to see whether its ABI fits:
// every one is N-API, so a Node of another NODE_MODULE_VERSION than Electron's loads it.
//
//   node tools/dlopen-natives.cjs ~/RiderProjects/VsCompiled
const path = require('path');
const root = process.argv[2];
const files = [
 'kerberos/build/Release/kerberos.node',
 '@vscode/policy-watcher/build/Release/vscode-policy-watcher.node',
 '@vscode/native-watchdog/build/Release/watchdog.node',
 '@vscode/fs-copyfile/build/Release/vscode_fs.node',
 '@vscode/spdlog/build/Release/spdlog.node',
 '@vscode/os-proxy-resolver-darwin-arm64/os_proxy_resolver.node',
 '@vscode/sqlite3/build/Release/vscode-sqlite3.node',
 'node-pty/build/Release/pty.node',
 'native-keymap/build/Release/keymapping.node',
 '@parcel/watcher/build/Release/watcher.node',
 'native-is-elevated/build/Release/iselevated.node',
 'bufferutil/build/Release/bufferutil.node',
 'utf-8-validate/build/Release/validation.node',
];
for (const f of files) {
  const p = path.join(root, 'node_modules', f);
  try { const m = { exports: {} }; process.dlopen(m, p); console.log('OK  ', f, Object.keys(m.exports).slice(0, 6).join(',')); }
  catch (e) { console.log('FAIL', f, e.message.split('\n')[0]); }
}
console.log('node', process.versions.node, 'modules', process.versions.modules, 'napi', process.versions.napi);
