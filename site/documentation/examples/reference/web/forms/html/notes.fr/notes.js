const form = document.querySelector("#form");
const out = document.querySelector("#out");

function check(data) {
  if (data.get("name").trim() === "") {
    return "Écrivez votre prénom.";
  }
  if (Number(data.get("pads")) > 9) {
    return "Neuf nénuphars au plus.";
  }
  return "";
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  const data = new FormData(form);
  out.textContent = check(data)
    || data.get("name") + " commande "
       + data.get("pads");
});
