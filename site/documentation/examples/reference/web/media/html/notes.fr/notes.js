// Un son fabriqué sur place : un WAV de trois notes.
function chime() {
  const rate = 22050, seconds = 1.5;
  const count = rate * seconds;
  const view = new DataView(
    new ArrayBuffer(44 + count * 2));
  const word = (at, text) => [...text].forEach(
    (c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, 36 + count * 2, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, count * 2, true);
  for (let i = 0; i < count; i++) {
    const t = i / rate;
    const note = [523, 659, 784][Math.floor(t * 2)];
    const fade = 1 - ((t * 2) % 1);
    view.setInt16(44 + i * 2,
      Math.sin(t * note * 2 * Math.PI) * fade * 20000,
      true);
  }
  return new Blob([view], { type: "audio/wav" });
}

const sound = new Audio(URL.createObjectURL(chime()));
const out = document.querySelector("#out");
sound.volume = 0.5;

document.querySelector("#play").onclick = () => {
  sound.currentTime = 0;
  sound.play();
};
document.querySelector("#volume").oninput = (event) => {
  sound.volume = event.target.value;
};
sound.ontimeupdate = () => {
  out.textContent = `${sound.currentTime.toFixed(1)} s ` +
    `sur ${sound.duration.toFixed(1)} s`;
};
sound.onended = () => (out.textContent = "Terminé.");
