const text = document.querySelector("#text");
const bytes = () => new TextEncoder().encode(text.value);
const hex = (buffer) => [...new Uint8Array(buffer)]
  .map((b) => b.toString(16).padStart(2, "0"))
  .join("");

async function fingerprint() {
  const hash =
    await crypto.subtle.digest("SHA-256", bytes());
  document.querySelector("#hash").textContent =
    hex(hash);
}

document.querySelector("#seal").onclick = async () => {
  const key = await crypto.subtle.generateKey(
    { name: "AES-GCM", length: 256 },
    false, ["encrypt", "decrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const how = { name: "AES-GCM", iv };
  const sealed =
    await crypto.subtle.encrypt(how, key, bytes());
  const open =
    await crypto.subtle.decrypt(how, key, sealed);
  document.querySelector("#out").textContent =
    `${sealed.byteLength} octets scellés, ouverts : ` +
    new TextDecoder().decode(open);
};

text.oninput = fingerprint;
fingerprint();
