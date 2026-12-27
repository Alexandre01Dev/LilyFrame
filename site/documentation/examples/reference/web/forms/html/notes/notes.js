const form = document.querySelector("#form");
const out = document.querySelector("#out");

function check(data) {
  if (data.get("name").trim() === "") {
    return "Write your name.";
  }
  if (Number(data.get("pads")) > 9) {
    return "Nine lily pads at most.";
  }
  return "";
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  const data = new FormData(form);
  out.textContent = check(data)
    || data.get("name") + " orders "
       + data.get("pads");
});
