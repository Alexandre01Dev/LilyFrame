// This file runs beside the page. It has no page of its own.
onmessage = (event) => {
  const limit = event.data;
  const composite = new Uint8Array(limit);
  let count = 0;
  for (let n = 2; n < limit; n++) {
    if (composite[n]) continue;
    count++;
    for (let m = n * n; m < limit; m += n) composite[m] = 1;
  }
  postMessage(count + ' primes');
};
