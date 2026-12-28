const text = document.querySelector("#text");
const out = document.querySelector("#out");

function show() {
  const kept = localStorage.getItem("draft");
  out.textContent = kept === null
    ? "Rien de gardé."
    : `Gardé : ${kept}`;
}

text.value =
  localStorage.getItem("draft") ?? "Arroser les nénuphars";

text.oninput = () => {
  localStorage.setItem("draft", text.value);
  show();
};

document.querySelector("#clear").onclick = () => {
  localStorage.removeItem("draft");
  text.value = "";
  show();
};

show();
