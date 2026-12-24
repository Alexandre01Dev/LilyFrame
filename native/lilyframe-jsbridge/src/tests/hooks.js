  // What the bridge's own tests may do to a page and nothing else can: this file is in their build alone (lib.rs's
  // `test_hooks`). It forgets which modules were not there (`modulesHad`): module_graph.rs then has the engine link and run
  // what a failed graph left, which no page does once a file was missing.
  Object.defineProperty(globalThis, Symbol.for('forget the missing modules'), { value: () => { for (const [name, there] of modulesHad) if (!there) modulesHad.delete(name); } });
