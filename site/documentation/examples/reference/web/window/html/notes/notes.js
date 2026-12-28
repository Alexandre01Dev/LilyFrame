const size = document.querySelector("#size");
const address = document.querySelector("#address");
const sure = document.querySelector("#sure");

function measure() {
  size.textContent =
    innerWidth + " × " + innerHeight;
}
addEventListener("resize", measure);
measure();

let page = 1;
document.querySelector("#next").onclick = () => {
  page += 1;
  history.pushState({ page }, "", "#" + page);
  address.textContent = location.hash;
};
addEventListener("popstate", () => {
  address.textContent = location.hash;
});

document.querySelector("#ask").onclick = () => {
  sure.showModal();
};
sure.addEventListener("close", () => {
  address.textContent = sure.returnValue;
});
