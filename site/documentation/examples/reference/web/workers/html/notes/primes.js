onmessage = (event) => {
  const top = event.data;
  const out = new Uint8Array(top);
  let count = 0;
  for (let n = 2; n < top; n++) {
    if (out[n]) continue;
    count++;
    for (let m = n * n; m < top; m += n) out[m] = 1;
  }
  postMessage(count);
};
