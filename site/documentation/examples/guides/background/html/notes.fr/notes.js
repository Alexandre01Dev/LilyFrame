const found = document.querySelector('[role=status]');
const worker = new Worker('work.js');
worker.onmessage = (event) => {
    found.textContent = event.data;
};

document.querySelector('#count').onclick = () => {
  found.textContent = 'Calcul en cours…';
  worker.postMessage(3000000);
};

let taps = 0;
document.querySelector('#tap').onclick = (event) => {
  taps++;
  event.target.textContent = 'Appuis : ' + taps;
};
