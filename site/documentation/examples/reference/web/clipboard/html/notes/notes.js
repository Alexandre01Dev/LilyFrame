const from = document.querySelector("#from");
const out = document.querySelector("#out");

from.oncopy = (event) => {
  event.clipboardData.setData(
    "text/plain", `Address: ${from.value}`);
  event.preventDefault();
  out.textContent = "Copied.";
};

document.querySelector("#here").onpaste = (event) => {
  const data = event.clipboardData;
  const text = data.getData("text/plain");
  out.textContent = `You pasted: ${text}`;
};
