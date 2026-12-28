const note = document.querySelector(".note");

for (const one of document.querySelectorAll("button")) {
  one.addEventListener("click", () => {
    note.textContent = one.value;
  });
}
