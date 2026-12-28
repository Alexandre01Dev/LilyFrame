// What moves in a page that is only read: the light the reader chose, the language, the menus, the way to the search, the
// section being read. The build makes one script of this file, bloc.js and live.js, for every page (tools/shared.mjs).

const says = document.querySelector("[data-says]")?.dataset ?? {};

// ---- The light: night, day, or that of the reader's system. page.html has already put it on <html data-theme="…">, before
// anything was drawn, and what was chosen in data-choice; the style sheets know data-theme and nothing else.
{
    const root = document.documentElement, KEY = "lilyframe-theme";
    const bar = document.querySelector('meta[name="theme-color"]'), night = bar.content;
    const system = matchMedia("(prefers-color-scheme: dark)");
    const show = (choice) => {
        root.dataset.choice = choice;
        root.dataset.theme = choice === "auto" ? (system.matches ? "dark" : "light") : choice;
        // The browser's own bar.
        bar.content = root.dataset.theme === "dark" ? night : bar.dataset.light;
        for (const button of document.querySelectorAll("[data-theme-choice]")) button.setAttribute("aria-pressed", String(button.dataset.themeChoice === choice));
    };
    const choose = (choice) => {
        show(choice);
        try { localStorage.setItem(KEY, choice); } catch { /* a browser that keeps nothing: the choice lasts as long as the page */ }
    };
    show(root.dataset.choice ?? "dark");
    for (const button of document.querySelectorAll("[data-theme-choice]")) button.addEventListener("click", () => choose(button.dataset.themeChoice));
    for (const button of document.querySelectorAll("[data-theme-turn]")) button.addEventListener("click", () => choose(root.dataset.theme === "dark" ? "light" : "dark"));
    system.addEventListener("change", () => show(root.dataset.choice));
    // It was changed in another tab, or on the page one comes back from.
    const again = () => { try { show(localStorage.getItem(KEY) ?? root.dataset.choice); } catch { /* nothing is kept */ } };
    addEventListener("storage", (event) => { if (event.key === KEY) again(); });
    addEventListener("pageshow", (event) => { if (event.persisted) again(); });
}

// ---- The language. A link of the menu leads to this page in another language, and to the same section of it. The choice is
// kept. A reader who has chosen none, on a page that exists in their language, is told so once: nobody is sent anywhere.
{
    const KEY = "lilyframe-language", here = document.documentElement.lang;
    const links = [...document.querySelectorAll("[data-languages] a[hreflang]")];
    const read = () => { try { return localStorage.getItem(KEY); } catch { return null; } };
    const keep = (language) => { try { localStorage.setItem(KEY, language); } catch { /* it lasts as long as the page */ } };
    for (const link of links) {
        link.addEventListener("click", () => {
            keep(link.hreflang);
            link.hash = location.hash;
        });
    }
    const same = (one, other) => one.toLowerCase().split("-")[0] === other.toLowerCase().split("-")[0];
    const wanted = read() ? [read()] : [...navigator.languages];
    const first = wanted.find((language) => same(language, here) || links.some((link) => link.dataset.offer && same(language, link.hreflang)));
    const link = first && !same(first, here) && links.find((one) => one.dataset.offer && same(first, one.hreflang));
    if (link) {
        const offer = link.cloneNode();
        offer.className = "language-offer";
        offer.textContent = link.dataset.offer;
        offer.addEventListener("click", () => {
            keep(link.hreflang);
            offer.hash = location.hash;
        });
        document.querySelector("header").after(offer);
        // Whoever goes on reading here has answered.
        for (const other of document.querySelectorAll("a[href]")) if (other !== offer && !links.includes(other)) other.addEventListener("click", () => keep(here));
    }
}

// ---- What opens and closes: the words of the bar, its menu and the list of the pages on a narrow screen. Each closes when
// one clicks elsewhere or presses Escape, which gives the focus back to what opened it.
{
    const bar = document.querySelector(".site-bar"), side = document.querySelector(".side");
    const folds = [[bar, bar.querySelector("[data-menu-open]")], [side, side?.querySelector("[data-pages-open]")]].filter(([, button]) => button).map(([box, button]) => {
        const word = button.textContent;
        const turn = (open) => {
            box.classList.toggle("open", open);
            button.setAttribute("aria-expanded", String(open));
            // The word of the menu says what it does now.
            if (button.dataset.close) button.textContent = open ? button.dataset.close : word;
        };
        button.addEventListener("click", () => turn(!box.classList.contains("open")));
        return { box, button, turn, isOpen: () => box.classList.contains("open") };
    });
    // The words of the bar that have parts under them: a click, or the mouse that stays on the word. One is open at a time.
    let timer = 0, byMouse = false;
    // The drawings come with the first hand on the bar, and stay.
    for (const name of ["pointerenter", "focusin"]) bar.addEventListener(name, () => bar.classList.add("drawn"), { once: true });
    const later = (work, wait) => { clearTimeout(timer); timer = setTimeout(work, wait); };
    const doors = [...bar.querySelectorAll("[data-door]")].map((button) => ({ box: button.parentElement, button, isOpen: () => button.getAttribute("aria-expanded") === "true", turn: (open) => {
        clearTimeout(timer);
        byMouse = false;
        for (const other of doors) other.button.setAttribute("aria-expanded", String(open && other.button === button));
        bar.classList.toggle("under", open);
    } }));
    for (const door of doors) {
        const { box, button, turn, isOpen } = door;
        // The mouse has just opened it: the click that follows does not close it.
        button.addEventListener("click", () => { if (byMouse && isOpen()) byMouse = false; else turn(!isOpen()); });
        button.addEventListener("keydown", (event) => {
            if (event.key !== "ArrowDown") return;
            event.preventDefault();
            turn(true);
            box.querySelector(".cards a")?.focus();
        });
        button.addEventListener("pointerenter", (event) => { if (event.pointerType === "mouse" && !isOpen()) later(() => { turn(true); byMouse = true; }, doors.some((one) => one.isOpen()) ? 60 : 140); });
        box.addEventListener("pointerenter", () => { if (isOpen()) clearTimeout(timer); });
        box.addEventListener("pointerleave", (event) => { if (event.pointerType === "mouse") later(() => { if (isOpen()) turn(false); }, 240); });
    }
    // The keyboard has gone on: what it leaves closes.
    document.addEventListener("focusin", (event) => { for (const door of doors) if (door.isOpen() && !door.box.contains(event.target)) door.turn(false); });
    // The bar changes its form: nothing stays open in the other one.
    matchMedia("(max-width: 1160px)").addEventListener("change", () => { for (const one of [...doors, ...folds]) one.turn(false); });
    const all = [...doors, ...folds];
    document.addEventListener("pointerdown", (event) => { for (const one of all) if (one.isOpen() && !one.box.contains(event.target)) one.turn(false); });
    document.addEventListener("keydown", (event) => {
        const open = event.key === "Escape" && all.find((one) => one.isOpen());
        if (!open) return;
        open.turn(false);
        open.button.focus();
    });
    // The list opens where this page is.
    const here = side?.querySelector('[aria-current="page"]');
    if (here && side.scrollHeight > side.clientHeight) side.scrollTop = here.offsetTop - side.clientHeight / 2;
}

// ---- The search. Its script and its index come the first time one asks for it: "/", Cmd+K or Ctrl+K, a click on Search, an
// address that ends with ?q=. page.html writes on this script where they are.
{
    const { finder, index, root } = document.currentScript.dataset;
    const places = { index: new URL(index, document.baseURI).href, root };
    const load = () => import(new URL(finder, document.baseURI));
    const failed = (problem) => console.error("The search could not be loaded.", problem);
    const panel = [...document.querySelectorAll("[data-search]")].find((one) => !one.closest("dialog"));
    const link = document.querySelector("[data-search-open]");
    const open = () => {
        if (panel) panel.querySelector("input").focus();
        else load().then((program) => program.open(places)).catch((problem) => {
            failed(problem);
            if (link) location.href = link.href;
        });
    };
    link?.addEventListener("click", (event) => {
        // With a key held, or without its script, the link leads to the page of the search.
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        open();
    });
    for (const sign of ["pointerenter", "focus"]) link?.addEventListener(sign, () => load().then((program) => program.ready(places)).catch(() => {}), { once: true });
    document.addEventListener("keydown", (event) => {
        if (event.defaultPrevented || event.isComposing) return;
        // Where the letters are not Latin, the key is known by its place.
        const letter = /^[a-z]$/i.test(event.key) ? event.key.toLowerCase() : event.code === "KeyK" ? "k" : "";
        const typing = event.target.closest?.("input, textarea, select, [contenteditable], [role=textbox]");
        const slash = event.key === "/" && !typing && !event.metaKey && !event.ctrlKey && !event.altKey;
        if (!slash && !(letter === "k" && (event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey)) return;
        event.preventDefault();
        open();
    });
    const question = new URL(location.href).searchParams.get("q");
    if (panel) load().then((program) => program.inPage(panel, places, question ?? "", true)).catch(failed);
    else if (question) open();
}

// ---- The text: each section can be linked to, and on a narrow screen a row of a table becomes a small list, each value under
// the name of its column.
{
    for (const heading of document.querySelectorAll(".text > h2[id]")) {
        const anchor = document.createElement("a");
        anchor.className = "anchor";
        anchor.href = `#${heading.id}`;
        anchor.setAttribute("aria-label", says.link);
        heading.append(anchor);
    }
    for (const table of document.querySelectorAll(".text table")) {
        const names = [...table.querySelectorAll("thead th")].map((name) => name.textContent);
        for (const row of table.tBodies[0]?.rows ?? []) [...row.cells].forEach((cell, at) => { if (names[at]) cell.dataset.name = names[at]; });
    }
}

// ---- Reading: the contents mark the section one is in, and step aside while a wide piece passes under them.
{
    const contents = document.querySelector("[data-sections]");
    if (contents) {
        const links = [...contents.querySelectorAll('a[href^="#"]')];
        const sections = links.map((link) => document.getElementById(decodeURIComponent(link.hash.slice(1))));
        const wide = [...document.querySelectorAll(".text .wide")];
        let waiting = false;
        const read = () => {
            waiting = false;
            if (contents.offsetParent === null && getComputedStyle(contents).display === "none") return;
            // The last section whose title has passed the first third of the window; the last of all at the end of the page.
            const end = scrollY > 0 && scrollY + innerHeight > document.documentElement.scrollHeight - 80 && sections.at(-1)?.getBoundingClientRect().top < innerHeight;
            const at = end ? sections.length - 1 : sections.findLastIndex((section) => section?.getBoundingClientRect().top < innerHeight * .3);
            links.forEach((link, one) => (one === at ? link.setAttribute("aria-current", "location") : link.removeAttribute("aria-current")));
            const now = links[at];
            contents.style.setProperty("--seen", now ? 1 : 0);
            if (now) contents.style.setProperty("--at", `${now.offsetTop + now.offsetHeight / 2}px`);
            const box = contents.getBoundingClientRect();
            contents.classList.toggle("covered", wide.some((piece) => {
                const { right, top, bottom } = piece.getBoundingClientRect();
                return right > box.left && top < box.bottom + 16 && bottom > box.top - 16;
            }));
        };
        const later = () => {
            if (!waiting) requestAnimationFrame(read);
            waiting = true;
        };
        addEventListener("scroll", later, { passive: true });
        addEventListener("resize", later, { passive: true });
        later();
    }
}
