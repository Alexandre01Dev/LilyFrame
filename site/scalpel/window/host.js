// host.js: what Scalpel's window finds around it. On a computer it is Scalpel's own program; here it is this page.
import * as machine from "./machine.js";
import { watch } from "./french.js";

const asked = new URLSearchParams(location.search);
machine.choose("lang", asked.get("lang") === "fr" ? "fr" : "en");
globalThis.machine = machine;
watch(() => machine.chosen("lang"));

// The window's messages: std.dom's `send` and `onMessage`.
globalThis.froglet = { send() {} };

// Its clock's ticks, which the page around stops while nobody looks: hold(true), hold(false).
let held = false;
const every = globalThis.setInterval.bind(globalThis);
globalThis.setInterval = (f, ms, ...rest) => every(() => { if (!held) f(...rest); }, ms);
globalThis.hold = (on) => { held = on; };
