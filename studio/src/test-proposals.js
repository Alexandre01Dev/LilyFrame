// Optional web host. Serve this site under /studio/ in the same local dist as Kassina.
// The core session stays in the fragment. Only the embedded module calls its own core.
(() => {
    if (location.protocol !== "http:" || location.hostname !== "127.0.0.1" ||
        location.pathname !== "/studio/src/studio.html" || window.top !== window) return;
    const token = new URLSearchParams(location.hash.slice(1)).get("token");
    if (!/^[\w-]{43}$/.test(token || "")) return;
    history.replaceState(null, "", location.pathname + location.search + "#/tests");
    document.documentElement.setAttribute("data-test-proposals", "");

    function element(tag, parent, style, text) {
        const node = document.createElement(tag);
        if (style) node.className = style;
        if (text) node.textContent = text;
        parent.append(node);
        return node;
    }

    // Keep the frame alive on dismissal so a pending or completed proposal remains reviewable.
    let active;
    document.addEventListener("click", event => {
        const button = event.target.closest("#tests button[data-ask]");
        if (!button || button.getAttribute("aria-disabled") === "true" || !button.dataset.summary) return;
        const labels = document.getElementById("test-proposal-labels").dataset;
        if (active && active.reopen()) return;

        const dialog = element("dialog", document.body, labels.dialog);
        dialog.id = "test-proposal";
        dialog.setAttribute("aria-labelledby", "test-proposal-title");
        const title = element("strong", dialog, "", button.textContent.trim());
        title.id = "test-proposal-title";
        const status = element("div", dialog, "", labels.review);
        status.setAttribute("role", "status");
        const preview = element("textarea", dialog, labels.preview);
        preview.setAttribute("aria-labelledby", title.id);
        preview.value = button.dataset.summary;
        preview.maxLength = 8000;
        const row = element("div", dialog, labels.row);
        const send = element("button", row, labels.primary, labels.send);
        const close = element("button", row, labels.button, labels.close);
        close.onclick = () => dialog.close();
        preview.oninput = () => { send.disabled = !preview.value.trim(); };
        let request, timer, frame, observer, waiting = false, presented = false;

        function post(type, value) {
            const payload = JSON.stringify({ lily: 1, type, value });
            frame.contentWindow.postMessage({ froglet: "message", channel: "kassina", payload }, location.origin);
        }

        function finish(message, code) {
            waiting = false;
            observer?.disconnect();
            clearTimeout(timer);
            status.textContent = message;
            window.removeEventListener("message", receive);
            if (code === "unavailable") {
                const settings = element("button", row, labels.button, labels.settings);
                settings.onclick = () => post("open", "reglages.modeles");
            }
            presented = dialog.open;
        }

        function receive(event) {
            const data = event.data;
            if (event.origin !== location.origin || event.source !== frame.contentWindow ||
                data?.froglet !== "send" || data.channel !== "kassina") return;
            try {
                const reply = JSON.parse(data.payload);
                if (reply.lily !== 1) return;
                if (reply.type === "proposal-ready" && reply.section === request && /^\d+$/.test(reply.value)) {
                    finish(labels.ready + " #" + reply.value);
                } else if (reply.type === "proposal-error") {
                    const error = JSON.parse(reply.value);
                    if (error.request !== request) return;
                    finish(error.code === "unavailable" ? labels.offline :
                        error.code === "busy" ? labels.busy : labels.error, error.code);
                }
            } catch {
                // A malformed envelope cannot complete a pending request.
            }
        }

        active = { reopen() {
            if (waiting || (frame && !presented)) {
                if (!waiting) presented = true;
                dialog.showModal();
                return true;
            }
            dialog.remove();
            return false;
        } };

        send.onclick = () => {
            if (frame || !preview.value.trim()) return;
            waiting = true;
            request = crypto.randomUUID();
            const value = JSON.stringify({ kind: button.dataset.ask, text: preview.value.trim(), request });
            status.textContent = labels.wait;
            preview.remove();
            send.remove();
            dialog.className = labels.expanded;
            row.prepend(title, status);
            close.focus();
            frame = element("iframe", dialog, labels.frame);
            frame.title = "Kassina";
            frame.referrerPolicy = "no-referrer";
            window.addEventListener("message", receive);
            timer = setTimeout(() => finish(labels.timeout), 120000);
            frame.onload = () => {
                if (!waiting) return;
                frame.onload = null;
                if (frame.contentDocument?.documentElement.dataset.embedded !== "frame") {
                    finish(labels.error);
                    return;
                }
                // The page runtime imports its logic asynchronously. The load event can precede
                // startPage, which installs the host listener before mounting the root.
                const doc = frame.contentDocument;
                function whenMounted() {
                    if (!waiting || !doc.querySelector("[data-kroot]")) return;
                    observer.disconnect();
                    post("ask", value);
                }
                observer = new MutationObserver(whenMounted);
                observer.observe(doc.body, { childList: true, subtree: true });
                whenMounted();
            };
            const root = document.documentElement;
            const theme = root.dataset.theme === "dark" ? "nd_olive" : "nl_olive";
            const lang = root.lang === "en" ? "en" : "fr";
            frame.src = "/embed.html#token=" + token + "&screen=spec&theme=" + theme + "&lang=" + lang;
        };
        dialog.showModal();
        preview.focus();
    });
})();
