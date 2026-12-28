const find = (name) => document.querySelector(name);
const fields = [find("#name"), find("#mail")];
const [name, mail] = fields;
const left = new Set();

// What is wrong with a field, or nothing: "".
const wrong = {
  name: (text) => (text ? "" : "Whose ticket is it?"),
  mail(text) {
    if (!text) return "Where do we send the ticket?";
    if (!text.includes("@")) {
      return "There is no @ in this address.";
    }
    if (text.endsWith("@")) {
      return "Write what comes after the @.";
    }
    return "";
  },
};

function draw() {
  find(".who").textContent = name.value || "Your name";
  const rug = find("#rug").checked;
  find("#extra").textContent = rug ? "1 blanket" : "";
  for (const one of fields) {
    const says = left.has(one) ? wrong[one.id](one.value) : "";
    one.setAttribute("aria-invalid", says !== "");
    find(`#${one.id}-says`).textContent = says;
  }
}

for (const one of fields) {
  one.addEventListener("blur", () => {
    left.add(one);
    draw();
  });
}
find("form").addEventListener("input", draw);
draw();
