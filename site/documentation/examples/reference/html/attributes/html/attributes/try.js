const box = document.querySelector('#box');

for (const b of document.querySelectorAll('[data-do]')) {
  b.onclick = () => {
    const what = b.dataset.do;
    if (what === 'dir') {
      box.dir = box.dir === 'rtl' ? 'ltr' : 'rtl';
    } else {
      box[what] = !box[what];
    }
  };
}
