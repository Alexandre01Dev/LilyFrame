const out = document.querySelector("#out");
const sheet = document.querySelector("#sheet");
const save = document.querySelector("#save");
const stop = document.querySelector("#stop");
const cancel = new AbortController();

function say(event) {
  out.textContent = event.type
    + " sur " + event.target.id;
}

sheet.addEventListener("click", say, {
  signal: cancel.signal,
});

stop.addEventListener("click", () => {
  cancel.abort();
  out.textContent = "Plus personne n'écoute.";
});
