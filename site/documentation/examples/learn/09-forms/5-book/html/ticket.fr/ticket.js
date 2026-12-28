const find = (name) => document.querySelector(name);
const fields = [find("#name"), find("#mail")];
const [name, mail] = fields;
const left = new Set();
let sent = false;

// Ce qui ne va pas dans un champ, ou rien : "".
const wrong = {
  name: (text) => (text ? "" : "À qui est ce billet ?"),
  mail(text) {
    if (!text) return "Où envoyer le billet ?";
    if (!text.includes("@")) {
      return "Il n’y a pas de @ dans cette adresse.";
    }
    if (text.endsWith("@")) {
      return "Écrivez ce qui vient après le @.";
    }
    return "";
  },
};

function draw() {
  find(".who").textContent = name.value || "Votre nom";
  const rug = find("#rug").checked;
  find("#extra").textContent = rug ? "1 couverture" : "";
  for (const one of fields) {
    const says = left.has(one) ? wrong[one.id](one.value) : "";
    one.setAttribute("aria-invalid", says !== "");
    find(`#${one.id}-says`).textContent = says;
  }
  const right = fields.every((one) => !wrong[one.id](one.value));
  find(".stamp").textContent = sent && right ? "Réservé" : "";
}

for (const one of fields) {
  one.addEventListener("blur", () => {
    left.add(one);
    draw();
  });
}
find("form").addEventListener("input", draw);
find("form").addEventListener("submit", (event) => {
  event.preventDefault();
  for (const one of fields) left.add(one);
  sent = true;
  draw();
  find("[aria-invalid=true]")?.focus();
});
draw();
