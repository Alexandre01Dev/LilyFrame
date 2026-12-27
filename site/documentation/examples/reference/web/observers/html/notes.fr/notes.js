const list = document.querySelector("#list");
const count = document.querySelector("#count");
const size = document.querySelector("#size");

function tell() {
  count.textContent =
    "Lignes : " + list.children.length;
}

new MutationObserver(tell)
  .observe(list, { childList: true });

new ResizeObserver(([entry]) => {
  const { width, height } = entry.contentRect;
  size.textContent = "Liste : "
    + Math.round(width) + " × " + Math.round(height);
}).observe(list);

document.querySelector("#add").onclick = () => {
  const item = document.createElement("li");
  item.textContent = "Encore une";
  list.append(item);
};
tell();
