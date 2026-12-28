import { bars } from './bars.js';

const $ = (id) => document.getElementById(id);
const found = [];
const worker = new Worker('ways.js');

worker.onmessage = ({ data }) => {
  found.push(data);
  bars($('bars'), found);
  $('answer').textContent = `${found.length} nénuphars, ${data} chemins`;
  if (found.length < 28) worker.postMessage(found.length + 1);
};

$('count').addEventListener('click', () => {
  $('count').disabled = true;
  worker.postMessage(1);
});
