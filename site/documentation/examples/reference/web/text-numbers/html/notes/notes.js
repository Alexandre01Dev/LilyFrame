const link = document.querySelector("#link");
const put = (id, value) => {
  document.querySelector(id).textContent = value;
};

function read() {
  const url = URL.parse(link.value);
  put("#address", url
    ? url.hostname + " " + url.searchParams.get("tag")
    : "not an address");
}
link.addEventListener("input", read);
read();

put("#price", new Intl.NumberFormat("en", {
  style: "currency", currency: "EUR",
}).format(1234.5));

put("#day", new Intl.DateTimeFormat("en", {
  dateStyle: "long", timeZone: "UTC",
}).format(new Date("2026-12-27")));

const bytes = new TextEncoder().encode("é 🐸");
put("#bytes", bytes.length + " bytes");
