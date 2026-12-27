const text = document.querySelector("#text");
const out = document.querySelector("#out");

function show() {
  const kept = localStorage.getItem("draft");
  out.textContent = kept === null
    ? "Nothing kept yet."
    : `Kept: ${kept}`;
}

text.value =
  localStorage.getItem("draft") ?? "Water the lilies";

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
