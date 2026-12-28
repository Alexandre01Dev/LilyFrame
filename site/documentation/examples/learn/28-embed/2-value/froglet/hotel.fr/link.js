// Entre le programme et l’écran.
const here = globalThis.lilyframe;
const program = here?.watch ? here : pretend;

program.watch("floor", (floor) => document.dispatchEvent(
  new MessageEvent("floor", { data: String(floor) })));
