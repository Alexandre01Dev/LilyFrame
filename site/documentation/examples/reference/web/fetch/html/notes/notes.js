const out = document.querySelector("#out");

document.querySelector("#load").onclick = async () => {
  try {
    const answer = await fetch("pond.json");
    if (!answer.ok) throw new Error(answer.status);
    const pond = await answer.json();
    out.textContent =
      `${pond.lilies} lily pads, ${pond.frogs} frogs`;
  } catch (error) {
    out.textContent = `Not read: ${error.message}`;
  }
};
