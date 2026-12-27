import { money, share, whole } from "./share.js";

const find = (id) => document.getElementById(id);
const names = ["Lily", "Mint", "Moss", "Dew"];
let friends = 3;

function draw() {
  const total = whole(find("total").value);
  const parts = share(total * 100, friends);
  document.querySelector(".count b").textContent = friends;
  find("less").disabled = friends === 1;
  find("more").disabled = friends === 4;
  document.querySelector("ul").innerHTML = parts.map((part, i) =>
    `<li>${names[i]} <b>${money(part)}</b></li>`).join("");
  const sum = parts.reduce((all, part) => all + part, 0);
  find("together").textContent = money(sum);
}

find("total").addEventListener("input", draw);
find("new").addEventListener("click", () => {
  find("total").value = "";
  draw();
});
find("less").addEventListener("click", () => {
  friends -= 1;
  draw();
});
find("more").addEventListener("click", () => {
  friends += 1;
  draw();
});
draw();
