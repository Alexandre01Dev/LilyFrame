const out = document.querySelector("#out");
const worker = new Worker("primes.js");
let taps = 0;

worker.onmessage = (event) => {
  out.textContent = `${event.data} nombres premiers sous 3 000 000`;
};

document.querySelector("#go").onclick = () => {
  out.textContent = "Je compte…";
  worker.postMessage(3_000_000);
};

document.querySelector("#tap").onclick = () => {
  document.querySelector("#n").textContent = ++taps;
};
