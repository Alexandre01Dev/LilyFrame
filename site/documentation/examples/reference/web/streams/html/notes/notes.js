const out = document.querySelector("#out");
let reader;

function words(line) {
  const list = line.split(" ");
  return new ReadableStream({
    async pull(controller) {
      await new Promise((done) => setTimeout(done, 300));
      controller.enqueue(list.shift() + " ");
      if (list.length === 0) controller.close();
    },
  });
}

document.querySelector("#start").onclick = async () => {
  reader?.cancel();
  out.textContent = "";
  reader = words("Lily counts the lily pads with Mint")
    .getReader();
  const mine = reader;
  for (;;) {
    const { value, done } = await mine.read();
    if (done) break;
    out.textContent += value;
  }
};

document.querySelector("#stop").onclick = () => {
  reader?.cancel();
};
