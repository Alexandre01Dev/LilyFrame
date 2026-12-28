// Between the program and the screen.
const here = globalThis.lilyframe;
const program = here?.watch ? here : pretend;

program.watch("floor", (floor) => document.dispatchEvent(
  new MessageEvent("floor", { data: String(floor) })));

globalThis.froglet = {
  send(name, floor) { program.app[name](Number(floor)); },
};
