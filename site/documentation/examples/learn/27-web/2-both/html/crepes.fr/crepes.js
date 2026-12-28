const find = (name) => document.querySelector(name);
const [fewer, more] = document.querySelectorAll("button");
const amounts = document.querySelectorAll("li b");
let people = 4;

function draw() {
  find(".stack").innerHTML = "<i></i>".repeat(people * 2);
  find(".people b").textContent =
    people === 1 ? "Une personne" : `${people} personnes`;
  const eggs = Math.floor((people * 3 + 3) / 4);
  [`${people * 60} g`, eggs, `${people * 12} cl`, `${people * 8} g`]
    .forEach((text, i) => { amounts[i].textContent = text; });
  fewer.disabled = people === 1;
  more.disabled = people === 8;
}

fewer.addEventListener("click", () => { people -= 1; draw(); });
more.addEventListener("click", () => { people += 1; draw(); });
draw();
