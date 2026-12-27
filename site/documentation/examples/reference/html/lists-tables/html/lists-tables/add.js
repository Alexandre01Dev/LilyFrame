const rows = document.querySelector('#rows');
const sum = document.querySelector('#sum');

document.querySelector('#add').onclick = () => {
  const row = rows.insertRow();
  row.insertCell().textContent = 'Moss';
  row.insertCell().textContent = '2';
  sum.textContent = Number(sum.textContent) + 2;
};
