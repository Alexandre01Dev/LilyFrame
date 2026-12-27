const find = (name) => document.querySelector(name);
const fields = [find("#name"), find("#mail")];
const [name, mail] = fields;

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
    const says = wrong[one.id](one.value);
    one.setAttribute("aria-invalid", says !== "");
    find(`#${one.id}-says`).textContent = says;
  }
}

find("form").addEventListener("input", draw);
draw();
