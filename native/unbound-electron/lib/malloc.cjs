'use strict';
// macOS reads MallocSpaceEfficient before Node starts. Give it only to the
// runtime's own processes and take our default out of the environment before
// loading the app, so its terminals, debuggers and tools keep their settings.

/** Configure a private launch environment. A utility can have its own env. */
function configureNodeMalloc(env, parent = env, platform = process.platform) {
  if (platform !== 'darwin' || env.MallocSpaceEfficient !== undefined || parent.MallocSpaceEfficient !== undefined) return false;
  if (env.UNBOUND_ELECTRON_MALLOC_DEFAULT === '1' || parent.UNBOUND_ELECTRON_MALLOC_DEFAULT === '1') return false;
  env.MallocSpaceEfficient = '1';
  env.UNBOUND_ELECTRON_MALLOC_SET = '1';
  return true;
}

/** A value set by the caller, even an empty string, stays as it was. */
function restoreNodeEnv(env = process.env, platform = process.platform) {
  if (platform !== 'darwin' || env.UNBOUND_ELECTRON_MALLOC_SET !== '1') return;
  delete env.UNBOUND_ELECTRON_MALLOC_SET;
  if (env.MallocSpaceEfficient === '1') delete env.MallocSpaceEfficient;
}

module.exports = { configureNodeMalloc, restoreNodeEnv };
