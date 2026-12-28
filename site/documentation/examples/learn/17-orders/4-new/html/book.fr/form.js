import { dots } from "./jar.js";
import { add, flavours } from "./orders.js";

const form = document.querySelector("form");
const find = (name) => form.querySelector(name);
let jars = [0, 0, 0, 0];

function choose(more) {
  jars = more;
  find(".dots").innerHTML = dots(jars);
}

flavours.forEach((name, kind) => {
  const button = document.createElement("button");
  button.type = "button";
  button.dataset.kind = kind;
  button.textContent = name;
  button.addEventListener("click", () => choose(
    jars.map((count, i) => count + (i === kind ? 1 : 0))));
  find(".pick").append(button);
});
find(".again").addEventListener("click",
  () => choose([0, 0, 0, 0]));

form.addEventListener("submit", (e) => {
  e.preventDefault();
  const name = find("#who").value;
  const wrong = name === "" ? "Dites pour qui."
    : jars.every((count) => count === 0)
      ? "Choisissez au moins un pot." : "";
  find(".wrong").textContent = wrong;
  if (wrong) return;
  add(name, jars);
  find("#who").value = "";
  choose([0, 0, 0, 0]);
});
