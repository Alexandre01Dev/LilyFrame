const form = document.querySelector("#form");
const text = document.querySelector("#text");
const list = document.querySelector("#list");

form.addEventListener("submit", (event) => {
  event.preventDefault();
  if (text.value.trim() === "") return;
  const item = document.createElement("li");
  item.className = "card";
  item.textContent = text.value;
  list.append(item);
  text.value = "";
});

list.addEventListener("click", (event) => {
  event.target.closest("li")?.classList.toggle("done");
});
