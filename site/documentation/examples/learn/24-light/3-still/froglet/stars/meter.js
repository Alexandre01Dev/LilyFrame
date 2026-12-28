// Counts what is on the page, and what a click makes again.
addEventListener("load", () => {
  const meter = document.createElement("footer");
  meter.innerHTML = `<b></b> elements on the page
    <b></b> made for the last click`;
  document.body.append(meter);
  const [all, made] = meter.querySelectorAll("b");
  let again = 0;

  const say = () => {
    const page = document.querySelectorAll(".sky *").length;
    all.textContent = page;
    made.textContent = again;
  };
  addEventListener("click", () => { again = 0; }, true);
  new MutationObserver((changes) => {
    for (const { addedNodes } of changes) {
      for (const one of addedNodes) {
        if (one.nodeType !== 1) continue;
        again += 1 + one.querySelectorAll("*").length;
      }
    }
    say();
  }).observe(document.querySelector("main"),
    { childList: true, subtree: true, attributes: true });
  again = 0;
  say();
});
