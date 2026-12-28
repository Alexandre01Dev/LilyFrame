const [fewer, more] = document.querySelectorAll("button");
const words = document.querySelector(".people p");
let people = 4;

function draw() {
  words.textContent = `Pour ${people}`;
  fewer.disabled = people === 1;
  for (const one of document.querySelectorAll(".list b")) {
    one.textContent = `${one.dataset.each * people} g`;
  }
}

fewer.addEventListener("click", () => {
  people = people - 1;
  draw();
});
more.addEventListener("click", () => {
  people = people + 1;
  draw();
});
