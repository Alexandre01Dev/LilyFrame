const out = document.querySelector("#out");

function describe(element) {
  const path = [];
  for (let at = element; at; at = at.parentElement) {
    path.unshift(at.localName);
  }
  const inside = element.childNodes.length;
  out.textContent = path.join(" > ")
    + ", nœuds dedans : " + inside;
}

document.addEventListener("click", (event) => {
  describe(event.target);
});
describe(document.querySelector("li"));
