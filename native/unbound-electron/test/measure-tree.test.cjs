'use strict';
// tools/measure-tree.cjs: its cases, the role it gives each process of an Electron app and of the same app on
// unbound-electron, the tree below a command, and the medians it reports.
const test = require('node:test');
const assert = require('node:assert/strict');
const { parse, roleOf, tree, summarize } = require('../tools/measure-tree.cjs');

test('options, then cases each with its command, taken in turn', () => {
  const o = parse(['--runs', '2', '--at', '60000', '--case', 'real', 'env', 'A=1', 'Code', '--disable-telemetry', '--case', 'min', 'sh', 'run.sh', '--min']);
  assert.equal(o.runs, 2);
  assert.equal(o.at, 60000);
  assert.deepEqual(o.cases, [
    { name: 'real', command: ['env', 'A=1', 'Code', '--disable-telemetry'] },
    { name: 'min', command: ['sh', 'run.sh', '--min'] },
  ]);
  assert.throws(() => parse(['--runs', '2']), /no case/);
  assert.throws(() => parse(['--case', 'empty']), /case empty has no command/);
  assert.throws(() => parse(['--fast', '1', '--case', 'a', 'b']), /unknown option --fast/);
});

test("each process's role: Chromium's helpers, FrogLight's windows, VS Code's utility processes on either", () => {
  const app = '/Applications/Visual Studio Code.app/Contents';
  const helper = `${app}/Frameworks/Code Helper.app/Contents/MacOS/Code Helper`;
  const plugin = `${app}/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)`;
  const entry = (e) => ` HOME=/Users/a VSCODE_ESM_ENTRYPOINT=${e} TMPDIR=/tmp`;
  assert.equal(roleOf(`${app}/MacOS/Code --user-data-dir /tmp/u /src/app`, true), 'main');
  assert.equal(roleOf(`${helper} (Renderer) --type=renderer --user-data-dir=/tmp/u`, false), 'renderer');
  assert.equal(roleOf(`${helper} --type=gpu-process`, false), 'gpu');
  assert.equal(roleOf(`${helper} --type=utility --utility-sub-type=network.mojom.NetworkService`, false), 'network');
  assert.equal(roleOf(`${helper} --type=utility --utility-sub-type=node.mojom.NodeService`, false, entry('vs/code/electron-utility/sharedProcess/sharedProcessMain')), 'shared process');
  assert.equal(roleOf(`${plugin} --type=utility --utility-sub-type=node.mojom.NodeService`, false, entry('vs/workbench/api/node/extensionHostProcess')), 'extension host');
  assert.equal(roleOf(`${plugin} --type=utility`, false), 'extension host');
  assert.equal(roleOf(`${helper} --type=utility --utility-sub-type=node.mojom.NodeService`, false), 'utility');
  // (A language server the extension host starts with the Plugin helper is a language server, not an extension host.)
  assert.equal(roleOf(`${plugin} /x/json-language-features/server/dist/node/jsonServerMain --node-ipc --clientProcessId=4`, false), 'language server');
  assert.equal(roleOf(`${app}/Frameworks/Electron Framework.framework/Helpers/chrome_crashpad_handler --monitor-self`, false), 'crashpad');
  const ts = '/x/extensions/node_modules/typescript/lib';
  assert.equal(roleOf(`${plugin} --max-old-space-size=3072 ${ts}/tsserver.js --serverMode partialSemantic --useNodeIpc`, false), 'tsserver');
  assert.equal(roleOf(`${plugin} ${ts}/typingsInstaller.js --globalTypingsCacheLocation /c --enableTelemetry`, false), 'typings installer');

  const node = '/opt/homebrew/bin/node';
  assert.equal(roleOf(`${node} /lf/native/unbound-electron/bin/unbound-electron.js /root --user-data-dir /tmp/u`, true), 'main');
  assert.equal(roleOf('/lf/target/release/froglight --site /root --page out/workbench.html --electron /tmp/s/main.sock', false), 'window');
  // (scalpel's own tree: its launcher on top, the window's main process unbound-electron's below it, still the main.)
  assert.equal(roleOf(`${node} tools/scalpel.cjs --lang fr`, true), 'launcher');
  assert.equal(roleOf(`${node} --max-semi-space-size=1 /lf/native/unbound-electron/bin/unbound-electron.js /lf/tools/scalpel-window`, false), 'main');
  assert.equal(roleOf(`${node} --nolazy --inspect=5878 /lf/lib/utility-child.cjs /root/out/bootstrap-fork.js`, false, entry('vs/platform/agentHost/node/agentHostMain')), 'agent host');
  assert.equal(roleOf(`${node} /lf/lib/utility-child.cjs /root/out/bootstrap-fork.js`, false, entry('vs/platform/terminal/node/ptyHostMain')), 'pty host');
  assert.equal(roleOf(`${node} /lf/lib/utility-child.cjs /root/out/bootstrap-fork.js`, false, entry('vs/some/newMain')), 'utility newMain');
  assert.equal(roleOf(`${node} /lf/lib/utility-child.cjs /root/out/bootstrap-fork.js`, false), 'utility');
  assert.equal(roleOf('/x/copilot-runtime --headless --no-auto-update', false), 'copilot-runtime');
  assert.equal(roleOf(`${node} --max-old-space-size=3072 /root/extensions/node_modules/typescript/lib/tsserver.js --useNodeIpc`, false), 'tsserver');
});

test('the tree below a command, its shells left out, its main process the first one kept', () => {
  const table = [
    '  100     1 /bin/sh -c tools/vscode-desktop.sh run',
    '  101   100 bash tools/vscode-desktop.sh run',
    '  102   101 /opt/homebrew/bin/node /lf/bin/unbound-electron.js /root',
    '  103   102 /lf/target/release/froglight --site /root',
    '  104   102 /opt/homebrew/bin/node /lf/lib/utility-child.cjs /root/out/bootstrap-fork.js',
    '  105   104 /x/copilot-runtime --headless',
    '  200     1 /opt/homebrew/bin/node someone-else.js',
  ].join('\n');
  const environments = '  104   102 /opt/homebrew/bin/node /lf/lib/utility-child.cjs /root/out/bootstrap-fork.js HOME=/h VSCODE_ESM_ENTRYPOINT=vs/workbench/api/node/extensionHostProcess\n';
  const found = tree(table, 100, environments);
  assert.deepEqual(found.map((p) => [p.pid, p.role]), [[102, 'main'], [103, 'window'], [104, 'extension host'], [105, 'copilot-runtime']]);
});

test("the medians: of the process count, of each sample's sums, and of each role's", () => {
  const p = (role, footprint, rss) => ({ role, footprint: footprint * 1048576, rss: rss * 1048576 });
  const samples = [
    [p('main', 60, 90), p('window', 600, 300), p('utility', 100, 40), p('utility', 30, 20)],
    [p('main', 62, 92), p('window', 620, 310), p('utility', 110, 40)],
    [p('main', 58, 88), p('window', 580, 290), p('utility', 90, 40), p('utility', 40, 20)],
  ];
  const r = summarize(samples);
  assert.equal(r.samples, 3);
  assert.equal(r.processes, 4);
  assert.equal(r.footprint, 790); // 790, 792, 768
  assert.deepEqual(r.footprintRange, [768, 792]);
  assert.equal(r.rss, 442); // 450, 442, 438
  assert.deepEqual(r.roles.utility, { count: 2, footprint: 130, rss: 60 });
  assert.deepEqual(r.roles.window, { count: 1, footprint: 600, rss: 300 });
});
