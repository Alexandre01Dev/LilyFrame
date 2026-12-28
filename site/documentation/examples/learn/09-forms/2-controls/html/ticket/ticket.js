const find = (name) => document.querySelector(name);
const fields = [find("#name"), find("#mail")];
const [name, mail] = fields;

function draw() {
  find(".who").textContent = name.value || "Your name";
  const rug = find("#rug").checked;
  find("#extra").textContent = rug ? "1 blanket" : "";
}

find("form").addEventListener("input", draw);
