import { holds, title, words } from "./days.js";
import * as files from "./files.js";

const find = (name) => document.querySelector(name);
const main = find("main");
const paper = find("textarea");
const waters = document.querySelectorAll(".waters button");
let days = files.all();
let day = days[days.length - 1];
let timer = 0;

function line(one) {
  const li = document.createElement("li");
  li.innerHTML = `<button data-water="${one.water}"
    aria-current="${one === day}"><i></i><b>${one.number}</b>
    <span></span></button>`;
  li.querySelector("span").textContent = title(one);
  li.firstChild.addEventListener("click", () => open(one));
  return li;
}

function draw() {
  main.dataset.water = day.water;
  find("h2 b").textContent = day.number;
  find(".count").textContent = `${words(day.text)} mots`;
  for (const one of waters) {
    one.setAttribute("aria-pressed", one.dataset.water === day.water);
  }
  const found = days.filter((one) =>
    holds(one, find("#search").value));
  find("ul").replaceChildren(...found.toReversed().map(line));
  find(".none").hidden = found.length > 0;
  find(".kept").textContent = timer ? "J’écris" : "Gardé";
}

// Écrit une demi-seconde après la dernière lettre.
function change(values) {
  Object.assign(day, values);
  clearTimeout(timer);
  timer = setTimeout(keep, 500);
  draw();
}
function keep() {
  clearTimeout(timer);
  timer = 0;
  files.write(day);
  draw();
}
function open(next) {
  if (timer) keep();
  day = next;
  paper.value = day.text;
  draw();
}
function fresh() {
  const next = { number: days.length + 1, water: "calm", text: "" };
  days.push(next);
  find("#search").value = "";
  show(false);
  open(next);
  files.write(next);
}
function show(on) {
  find(".menu").hidden = !on;
  find(".open").setAttribute("aria-expanded", on);
}
function seek() {
  show(false);
  find("#search").focus();
}

paper.addEventListener("input", () => change({ text: paper.value }));
for (const one of waters) {
  one.addEventListener("click", () => change({ water: one.dataset.water }));
}
find(".new").addEventListener("click", fresh);
find("#search").addEventListener("input", draw);
find(".open").addEventListener("click",
  () => show(find(".menu").hidden));
find(".fresh").addEventListener("click", fresh);
find(".seek").addEventListener("click", seek);
addEventListener("keydown", (e) => {
  if (!e.metaKey && !e.ctrlKey) return;
  if (e.key === "n") { e.preventDefault(); fresh(); }
  if (e.key === "f") { e.preventDefault(); seek(); }
});
open(day);
