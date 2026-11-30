
  // ---- The start: the hooks given to the host, then the main script (an ES module or CommonJS, as Node decides). ----

  lf.setHooks({ tick, event: onEvent, resolve: resolveHook, dynamicImport: dynamicImportHook, importMeta: importMetaHook, rejection: onRejection });
  if (options.main) {
    try {
      Module.runMain(options.main);
    } catch (e) {
      uncaught(e, 'uncaughtException');
    }
  }
  drainTicks();
})
