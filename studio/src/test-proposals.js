// Optional web host. Serve this site under /studio/ in the same local dist as Kassina.
// The core session stays in the fragment. Only the embedded module calls its own core.
(() => {
    if (location.protocol !== "http:" || location.hostname !== "127.0.0.1" ||
        location.pathname !== "/studio/src/studio.html" || window.top !== window) return;
    const token = new URLSearchParams(location.hash.slice(1)).get("token");
    if (!/^[\w-]{43}$/.test(token || "")) return;
    const mode = new URLSearchParams(location.search).get("mode");
    const start = ["design", "spec"].includes(mode) ? mode : "tests";
    history.replaceState(null, "", location.pathname + location.search + "#/" + start);
    document.documentElement.setAttribute("data-test-proposals", "");

    function element(tag, parent, style, text) {
        const node = document.createElement(tag);
        if (style) node.className = style;
        if (text) node.textContent = text;
        parent.append(node);
        return node;
    }

    // Keep one live project across route changes. Reparenting an iframe reloads its document.
    let panel, slot, deadline, ready = false, failed = false;
    function place() {
        if (!panel) return;
        const bounds = slot?.getBoundingClientRect();
        const visible = ready && bounds?.width > 0 && bounds?.height > 0;
        panel.style.display = visible ? "block" : "none";
        if (!bounds) return;
        Object.assign(panel.style, { left: bounds.left + "px", top: bounds.top + "px",
            width: bounds.width + "px", height: bounds.height + "px" });
        slot.querySelector("#kassina-wait").style.display = ready ? "none" : "";
        const retry = slot.querySelector("#kassina-retry");
        retry.hidden = !failed;
        retry.style.display = failed ? "" : "none";
        const status = slot.querySelector("[role=status]");
        const text = failed ? slot.dataset.failure : slot.dataset.loading;
        if (status.textContent !== text) status.textContent = text;
    }
    function connect() {
        ready = failed = false;
        panel?.remove();
        clearTimeout(deadline);
        const frame = panel = document.createElement("iframe");
        frame.id = "studio-kassina";
        frame.title = "Kassina";
        frame.style.cssText = "position:fixed;display:none;border:0;z-index:3";
        deadline = setTimeout(() => {
            if (panel === frame && !ready) { failed = true; place(); }
        }, 12000);
        frame.onload = () => {
            if (panel !== frame) return;
            const doc = frame.contentDocument;
            if (!doc?.body) { failed = true; place(); return; }
            const observer = new MutationObserver(mounted);
            function mounted() {
                if (panel !== frame) { observer.disconnect(); return; }
                if (!doc.querySelector("[data-kroot] [data-fid='top.views']")) return;
                observer.disconnect();
                clearTimeout(deadline);
                ready = true;
                failed = false;
                place();
            }
            observer.observe(doc.body, { childList: true, subtree: true });
            mounted();
        };
        const theme = document.documentElement.dataset.theme === "dark" ? "nd_olive" : "nl_olive";
        const lang = document.documentElement.lang === "en" ? "en" : "fr";
        frame.src = "/embed.html#token=" + token + "&screen=spec&view=noeuds&theme=" + theme + "&lang=" + lang;
        document.body.append(frame);
        place();
    }
    const measure = new ResizeObserver(place);
    new MutationObserver(() => {
        const next = document.getElementById("kassina-workspace");
        if (slot === next) return;
        measure.disconnect();
        slot = next;
        if (next) {
            measure.observe(next);
            next.querySelector("#kassina-retry").onclick = connect;
            if (!panel) connect();
        }
        place();
    }).observe(document.body, { subtree: true, childList: true });
    window.addEventListener("resize", place);
    document.addEventListener("animationend", place);
    // Keep the frame alive on dismissal so a pending or completed proposal remains reviewable.
    let active;
    document.addEventListener("click", event => {
        const button = event.target.closest("#tests button[data-ask], #canvas-translate, #design-propose");
        if (!button || button.getAttribute("aria-disabled") === "true" || !button.dataset.summary) return;
        const translation = button.id === "canvas-translate";
        const design = button.id === "design-propose";
        const labels = document.getElementById(translation ? "canvas-proposal-labels" :
            design ? "design-proposal-labels" : "test-proposal-labels").dataset;
        const original = document.getElementById("canvas-draft");
        const baseline = original?.value;
        const context = { ...button.dataset };
        if (translation && (!original || !context.lang || !context.key || !context.revision)) return;
        if (active && active.reopen()) return;

        const dialog = element("dialog", document.body, labels.dialog);
        dialog.id = "test-proposal";
        dialog.setAttribute("aria-labelledby", "test-proposal-title");
        const title = element("strong", dialog, "", button.textContent.trim() +
            (translation ? " · FR → " + context.lang.toUpperCase() : ""));
        title.id = "test-proposal-title";
        const status = element("div", dialog, "", labels.review);
        status.setAttribute("role", "status");
        if (translation) {
            const source = element("p", dialog, labels.source, context.summary);
            source.lang = "fr";
        }
        const preview = element(translation ? "input" : "textarea", dialog, labels.preview);
        preview.setAttribute("aria-labelledby", title.id);
        preview.value = context.summary + (design ? "\n\n" : "");
        preview.maxLength = 8000;
        if (translation) {
            preview.setAttribute("aria-label", labels.target);
            preview.removeAttribute("aria-labelledby");
            preview.maxLength = 500;
            preview.value = "";
            preview.lang = context.lang;
            preview.dir = "auto";
            preview.remove();
        }
        const row = element("div", dialog, labels.row);
        const send = element("button", row, labels.primary, labels.send);
        const close = element("button", row, labels.button, labels.close);
        close.onclick = () => dialog.close();
        function empty() {
            return !preview.value.trim() || (design && preview.value.trim() === context.summary.trim());
        }
        preview.oninput = () => { send.disabled = empty(); };
        if (design) send.disabled = true;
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
                settings.onclick = () => {
                    if (translation) {
                        frame.hidden = false;
                        frame.style.removeProperty("display");
                        dialog.className = labels.expanded;
                    }
                    post("open", "reglages.modeles");
                };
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
                if (translation && reply.type === "proposal-ready" && reply.section === request) {
                    const draft = JSON.parse(reply.value);
                    if (draft.target !== context.lang || typeof draft.translation !== "string" ||
                        !draft.translation.trim() || draft.translation.length > 500 || /[\r\n]/.test(draft.translation)) {
                        finish(labels.error);
                        return;
                    }
                    finish(labels.review);
                    preview.value = draft.translation;
                    row.before(preview);
                    row.prepend(send);
                    preview.focus();
                    preview.select();
                } else if (!translation && reply.type === "proposal-ready" && reply.section === request && /^\d+$/.test(reply.value)) {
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

        function submit() {
            if (translation && frame) {
                if (waiting || !send.isConnected || !preview.value.trim()) return;
                const current = document.getElementById("canvas-translate");
                if (!current || original !== document.getElementById("canvas-draft") || original.value !== baseline ||
                    ["key", "lang", "project", "revision", "summary"].some(k => current.dataset[k] !== context[k])) {
                    status.textContent = labels.stale;
                    send.disabled = true;
                    return;
                }
                original.value = preview.value.trim();
                original.dispatchEvent(new Event("input", { bubbles: true }));
                dialog.close();
                original.focus();
                return;
            }
            if (frame || (!translation && empty())) return;
            waiting = true;
            request = crypto.randomUUID();
            const value = JSON.stringify({ kind: context.ask, text: translation ? context.summary : preview.value.trim(),
                target: translation ? context.lang : undefined, request });
            status.textContent = labels.wait;
            if (translation) {
                send.remove();
            } else {
                preview.remove();
                send.remove();
                dialog.className = labels.expanded;
                row.prepend(title, status);
            }
            close.focus();
            frame = element("iframe", dialog, labels.frame);
            frame.hidden = translation;
            if (translation) frame.style.display = "none";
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
        }
        send.onclick = submit;
        dialog.addEventListener("keydown", e => e.stopPropagation());
        dialog.showModal();
        if (translation) {
            dialog.dataset.translation = "true";
            dialog.addEventListener("close", () => {
                waiting = false;
                presented = true;
                clearTimeout(timer);
                observer?.disconnect();
                window.removeEventListener("message", receive);
                dialog.remove();
            }, { once: true });
            submit();
        } else {
            preview.focus();
            if (design) preview.setSelectionRange(preview.value.length, preview.value.length);
        }
    });
})();
