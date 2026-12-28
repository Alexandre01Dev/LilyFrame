import "./jar.js";
import { all, follow } from "./orders.js";
import { row } from "./row.js";

const list = document.querySelector(".list ul");
follow(() => list.replaceChildren(...all().map(row)));
