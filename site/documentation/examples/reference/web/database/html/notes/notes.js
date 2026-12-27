const list = document.querySelector("#list");
const open = indexedDB.open("pond", 1);

open.onupgradeneeded = () => {
  open.result.createObjectStore("seen", {
    autoIncrement: true,
  });
};

open.onsuccess = () => {
  const db = open.result;
  const store = (mode) =>
    db.transaction("seen", mode).objectStore("seen");

  function show() {
    store("readonly").getAll().onsuccess = (event) => {
      list.replaceChildren(
        ...event.target.result.map((name) => {
          const item = document.createElement("li");
          item.textContent = name;
          return item;
        }),
      );
    };
  }

  document.querySelector("#form").onsubmit = (event) => {
    event.preventDefault();
    const text = document.querySelector("#text").value;
    store("readwrite").add(text).onsuccess = show;
  };
  show();
};
