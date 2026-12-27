const text = document.querySelector("#text");
const out = document.querySelector("#out");
const selection = getSelection();

document.querySelector("#select").onclick = () => {
  const range = document.createRange();
  range.setStart(text.firstChild, 0);
  range.setEnd(text.firstChild, 4);
  selection.removeAllRanges();
  selection.addRange(range);
};

// Un appui doit garder la sélection
for (const button of document.querySelectorAll("button")) {
  button.addEventListener("mousedown",
    (event) => event.preventDefault());
}

document.addEventListener("selectionchange", () => {
  out.textContent = "Choisi : "
    + selection.toString();
});

document.querySelector("#mark").onclick = () => {
  if (selection.isCollapsed) return;
  const mark = document.createElement("mark");
  selection.getRangeAt(0).surroundContents(mark);
};
