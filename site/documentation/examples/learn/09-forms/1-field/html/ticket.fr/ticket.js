const find = (name) => document.querySelector(name);
const name = find("#name");

function draw() {
  find(".who").textContent = name.value || "Votre nom";
}

find("form").addEventListener("input", draw);
