const colour = document.querySelector("#colour");
const view = document.querySelector("#view");

async function draw() {
  const petals = [0, 60, 120, 180, -120, -60]
    .map((turn) => `<ellipse cx="50" cy="26" rx="11"
      ry="24" transform="rotate(${turn} 50 50)"/>`)
    .join("");
  const file = new File(
    [`<svg xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 100 100" fill="${colour.value}">
      ${petals}<circle cx="50" cy="50" r="10"
      fill="#f4c542"/></svg>`],
    "nenuphar.svg",
    { type: "image/svg+xml" },
  );
  URL.revokeObjectURL(view.src);
  view.src = URL.createObjectURL(file);
  const start = (await file.text()).slice(0, 4);
  document.querySelector("#out").textContent =
    `${file.name}, ${file.size} octets, ${start}…`;
}

colour.oninput = draw;
draw();
