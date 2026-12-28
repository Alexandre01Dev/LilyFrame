import "./bar.js";
import { discs, follow } from "./music.js";
import { drawShelf } from "./shelf.js";

const main = document.querySelector("main");
follow(() => drawShelf(main, discs));
