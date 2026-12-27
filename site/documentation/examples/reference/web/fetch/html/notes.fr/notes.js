const out = document.querySelector("#out");

document.querySelector("#load").onclick = async () => {
  try {
    const answer = await fetch("pond.json");
    if (!answer.ok) throw new Error(answer.status);
    const pond = await answer.json();
    out.textContent =
      `${pond.lilies} nénuphars, ${pond.frogs} grenouilles`;
  } catch (error) {
    out.textContent = `Pas lu : ${error.message}`;
  }
};
