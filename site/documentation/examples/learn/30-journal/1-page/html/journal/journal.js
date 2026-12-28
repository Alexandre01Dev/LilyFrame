const find = (name) => document.querySelector(name);
const main = find("main");
const paper = find("textarea");
const waters = document.querySelectorAll(".waters button");
const day = { number: 1, water: "sun", text: "" };

const words = (text) => text.split(/\s+/).filter(Boolean).length;

function draw() {
  main.dataset.water = day.water;
  find("h2 b").textContent = day.number;
  find(".count").textContent = `${words(day.text)} words`;
  for (const one of waters) {
    one.setAttribute("aria-pressed", one.dataset.water === day.water);
  }
}
paper.addEventListener("input", () => {
  day.text = paper.value;
  draw();
});
for (const one of waters) {
  one.addEventListener("click", () => {
    day.water = one.dataset.water;
    draw();
  });
}
draw();
