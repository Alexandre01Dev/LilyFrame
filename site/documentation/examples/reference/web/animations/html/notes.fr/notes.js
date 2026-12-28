const pad = document.querySelector("#pad");
const out = document.querySelector("#out");

const float = pad.animate(
  [{ transform: "translateX(0)" },
   { transform: "translateX(240px)" }],
  { duration: 2000, iterations: Infinity,
    direction: "alternate" });

function tell() {
  out.textContent = "État : " + float.playState;
}

document.querySelector("#pause").onclick = () => {
  float.playState === "paused"
    ? float.play() : float.pause();
  tell();
};

document.querySelector("#back").onclick = () => {
  float.reverse();
  tell();
};
tell();
