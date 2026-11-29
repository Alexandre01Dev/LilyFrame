// An app's own resolve hook answering `fs` with `node:original-fs`, as VS Code's bootstrap-esm does (register.test.cjs).
import { registerHooks } from 'node:module';
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === 'fs' && context.parentURL && context.parentURL.endsWith('uses-fs.mjs')) return { format: 'builtin', shortCircuit: true, url: 'node:original-fs' };
    return nextResolve(specifier, context);
  },
});
const { default: fs, readFileSync } = await import('./uses-fs.mjs');
process.stdout.write(JSON.stringify({ same: fs === (await import('node:fs')).default, named: typeof readFileSync }));
