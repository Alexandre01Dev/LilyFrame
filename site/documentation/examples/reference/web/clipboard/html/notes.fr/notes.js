const from = document.querySelector("#from");
const out = document.querySelector("#out");

from.oncopy = (event) => {
  event.clipboardData.setData(
    "text/plain", `Adresse : ${from.value}`);
  event.preventDefault();
  out.textContent = "Copié.";
};

document.querySelector("#here").onpaste = (event) => {
  const data = event.clipboardData;
  const text = data.getData("text/plain");
  out.textContent = `Vous avez collé : ${text}`;
};
