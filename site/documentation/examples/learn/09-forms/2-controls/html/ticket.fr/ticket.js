const find = (name) => document.querySelector(name);
const fields = [find("#name"), find("#mail")];
const [name, mail] = fields;

function draw() {
  find(".who").textContent = name.value || "Votre nom";
  const rug = find("#rug").checked;
  find("#extra").textContent = rug ? "1 couverture" : "";
}

find("form").addEventListener("input", draw);
