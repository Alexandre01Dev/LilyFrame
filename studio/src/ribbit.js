// Keep a single Ribbit Workbench alive while Studio replaces its mode-specific markup.
// Project credentials and file I/O stay in Studio. The frame receives only source text.
(() => {
    "use strict";
    const source = "/__project/source";
    const html = document.documentElement;
    const t = (fr, en) => html.lang.startsWith("fr") ? fr : en;
    const options = () => ({
        theme: html.dataset.theme === "light" ? "lily-light" : "lily-dark",
        locale: t("fr", "en")
    });
    let slot, host, pane, frame, path, status, reveal, jump, reload, save, timer;
    let active = "", mounted = false, target, failed, theme;
    const files = new Map();

    function send(data) {
        frame.contentWindow.postMessage({
            froglet: "message", channel: "ribbit", payload: JSON.stringify(data)
        }, location.origin);
    }

    let design;
    async function readBindings() {
        try {
            const data = await host.request("/__project/design");
            if (data?.fields && files.get(data.file)?.revision === data.revision) {
                design = data;
                paint();
            }
        } catch (error) {
            // Code remains available to repair a broken Design descriptor.
            console.warn("Design links unavailable", error.message);
        }
    }

    function binding(f) {
        if (!mounted || !f || f.dirty || f.busy || f.conflict || design?.file !== active ||
            design.revision !== f.revision) return;
        for (const field of design.fields) {
            if (field.line === f.line) return field;
            const row = field.lines?.find(item=>item.line<=f.line && item.end>=f.line);
            if (row) return {...field,block:row.id};
        }
    }

    function paint() {
        const f = files.get(active);
        const count = Array.from(files.values()).filter(item => item.dirty).length;
        let message = failed || t("Ouverture de Ribbit…", "Opening Ribbit…");
        if (mounted) {
            if (!f) message = t("Ouvrez un fichier", "Open a file");
            else if (f.conflict) message = t("Fichier modifié sur disque. Brouillon conservé.", "File changed on disk. Draft retained.");
            else if (f.error) message = f.error;
            else if (f.busy) message = f.busy;
            else if (f.dirty) message = t("Modifications non enregistrées", "Unsaved changes");
            else message = t("À jour", "Up to date");
            if (count > Number(!!f?.dirty)) message += t(" · Brouillons ", " · Drafts ") + count;
        }
        path.textContent = path.title = active || "Ribbit";
        status.textContent = message;
        status.dataset.error = String(!!(failed || f?.error || f?.conflict));
        const field = binding(f);
        reveal.hidden = !field;
        if (field) {
            reveal.textContent = t("Voir dans Design", "Show in Design");
            reveal.title = reveal.textContent + " · " + t(field.labelFr || field.label, field.label);
        }
        jump.hidden = !f?.diagnostic;
        if (f?.diagnostic) {
            jump.textContent = t("Ligne ", "Line ") + f.diagnostic.line;
            jump.title = f.diagnostic.file + ":" + f.diagnostic.line + ":" + f.diagnostic.column;
        }
        reload.textContent = failed ? t("Réessayer", "Retry") : t("Recharger", "Reload");
        reload.disabled = !failed && (!mounted || !f || !!f.busy);
        save.textContent = t("Enregistrer", "Save");
        save.title = save.textContent + " (Ctrl+S)";
        save.disabled = !mounted || !f?.dirty || !!f.busy || f.conflict;
    }

    function focus() {
        if (!mounted || !slot) return;
        frame.contentWindow.focus();
        if (target && files.has(target.file)) {
            send({ op: "open", file: target.file, line: target.line, column: target.column });
        } else send({ op: "focus" });
        target = null;
    }

    async function read(file) {
        const data = await host.request(source + "?file=" + encodeURIComponent(file));
        if (data.file !== file || typeof data.text !== "string" || data.revision == null) {
            throw new Error(t("Lecture impossible", "Could not read file") + " · " + file);
        }
        return data;
    }

    async function start() {
        failed = "";
        paint();
        try {
            const project = await host.request("/__project/files");
            if (!project.files.length) throw new Error(t("Aucun fichier source", "No source files"));
            const rows = await Promise.all(project.files.map(read));
            files.clear();
            for (const { file, revision } of rows) files.set(file, { revision, change: 0, line: 1 });
            readBindings();
            frame = document.createElement("iframe");
            frame.title = "Ribbit IDE";
            frame.src = "/__ribbit/index.html";
            pane.prepend(frame);
            timer = setTimeout(() => {
                if (!mounted) {
                    failed = t("Ribbit ne répond pas", "Ribbit is unavailable");
                    frame.remove();
                    frame = null;
                    paint();
                }
            }, 20000);
            frame.project = { name: project.name, files: rows.map(({ file, text }) => ({ file, text })) };
        } catch (error) {
            failed = error.message;
            paint();
        }
    }

    function diagnostic(message, file) {
        const match = /error (\w+): ([^\r\n]+)\s+-->\s+([^\r\n]+):(\d+):(\d+)/.exec(message);
        if (!match || match[3].replaceAll("\\", "/").replace(/^\.\//, "") !== file) return;
        return { file, code: match[1], message: match[2], line: Number(match[4]), column: Number(match[5]) };
    }

    async function write(f, { file, text, version }) {
        if (f.conflict) return;
        if (f.busy) {
            if (f.writing) f.queued = { file, text, version };
            return;
        }
        f.error = "";
        f.diagnostic = null;
        const change = f.change;
        f.busy = t("Enregistrement…", "Saving…");
        f.writing = true;
        paint();
        try {
            const data = await host.request(source, {
                method: "POST", body: JSON.stringify({ file, text, revision: f.revision })
            });
            if (data.file !== file || data.revision == null) throw new Error(t("Réponse invalide", "Invalid response"));
            f.revision = data.revision;
            if (!design || design.file === file) readBindings();
            send({ op: "saved", file, version });
            window.dispatchEvent(new CustomEvent("lily:source", { detail: { file, revision: f.revision } }));
        } catch (error) {
            f.conflict = error.status === 409;
            f.error = error.message;
            if (change === f.change && error.status === 422) {
                f.diagnostic = diagnostic(f.error, file);
                if (f.diagnostic) {
                    const d = f.diagnostic;
                    f.error = d.code + " · " + d.message;
                    send({ op: "diagnostic", ...d });
                }
            }
            f.queued = null;
        } finally {
            f.busy = "";
            f.writing = false;
            paint();
        }
        if (f.queued) {
            const next = f.queued;
            f.queued = null;
            write(f, next);
        }
    }

    async function refresh(file, manual) {
        const f = files.get(file);
        if (!f || f.busy) return;
        if (f.dirty && !manual) {
            f.conflict = true;
            paint();
            return;
        }
        if (f.dirty && !window.confirm(t("Remplacer le brouillon par la version sur disque ?", "Replace draft with the disk version?") + "\n" + file)) return;
        const discard = f.dirty ? f.change : undefined;
        f.error = "";
        f.diagnostic = null;
        f.busy = t("Lecture…", "Reading…");
        paint();
        try {
            const data = await read(file);
            f.pending = data.revision;
            send({ op: "replace", file, text: data.text, discard });
        } catch (error) {
            f.error = error.message;
            f.busy = "";
            paint();
        }
    }

    window.addEventListener("message", event => {
        if (!frame || event.origin !== location.origin || event.source !== frame.contentWindow ||
            event.data?.froglet !== "send" || event.data.channel !== "ribbit") return;
        let msg;
        try { msg = JSON.parse(event.data.payload); } catch { return; }
        if (!msg || typeof msg.op !== "string") return;
        const f = files.get(msg.file);
        if (msg.op === "ready" && frame.project) {
            send({ op: "init", ...frame.project, width: pane.clientWidth, ...options() });
            frame.project = null;
        } else if (msg.op === "mounted") {
            clearTimeout(timer);
            mounted = true;
            focus();
        } else if (msg.op === "active") {
            active = f ? msg.file : "";
        } else if (msg.op === "caret" && f && Number.isSafeInteger(msg.line) && msg.line > 0) {
            if (f.line === msg.line) return;
            f.line = msg.line;
            if (msg.file !== active) return;
        } else if (msg.op === "changed" && f) {
            if (f.change === msg.change && f.dirty === msg.dirty) return;
            f.change = msg.change;
            const update = f.dirty !== msg.dirty || f.error;
            f.error = "";
            f.diagnostic = null;
            f.dirty = msg.dirty;
            if (!update) return;
        } else if (msg.op === "save" && f) {
            write(f, msg);
        } else if (msg.op === "notice" && active) {
            files.get(active).error = msg.message;
        } else if ((msg.op === "replaced" || msg.op === "conflict") && f && f.pending != null) {
            f.conflict = msg.op === "conflict";
            if (!f.conflict) {
                f.revision = f.pending;
                if (!design || design.file === msg.file) readBindings();
            }
            f.pending = null;
            f.busy = "";
        } else return;
        paint();
    });

    function create() {
        host = window.lilyProject;
        pane = document.createElement("section");
        pane.id = "ribbit-pane";
        pane.setAttribute("aria-label", "Ribbit IDE");
        const bar = document.createElement("footer");
        path = document.createElement("code");
        status = document.createElement("span");
        status.setAttribute("role", "status");
        reveal = document.createElement("button");
        reveal.onclick = () => {
            const field = binding(files.get(active));
            if (field) window.dispatchEvent(new CustomEvent("lily:reveal", {
                detail: { file: active, id: field.id, revision: design.revision, ...(field.block && {block:field.block}) }
            }));
        };
        jump = document.createElement("button");
        jump.onclick = () => send({ op: "open", ...files.get(active).diagnostic });
        reload = document.createElement("button");
        reload.onclick = () => failed ? start() : refresh(active, true);
        save = document.createElement("button");
        save.setAttribute("aria-keyshortcuts", "Control+S Meta+S");
        save.onclick = () => send({ op: "save" });
        bar.append(path, status, reveal, jump, reload, save);
        pane.append(bar);
        document.body.append(pane);
        start();
    }

    function position() {
        if (!slot) return;
        const box = slot.getBoundingClientRect();
        pane.hidden = !box.width || !box.height;
        Object.assign(pane.style, {
            left: box.left + "px", top: box.top + "px", width: box.width + "px", height: box.height + "px"
        });
    }

    const size = new ResizeObserver(position);
    function connect() {
        const next = document.getElementById("project-code");
        if (!window.lilyProject?.request) return;
        if (slot !== next) {
            slot = next;
            size.disconnect();
            if (!slot) {
                if (pane) pane.hidden = true;
                return;
            }
            if (!pane) create();
            size.observe(slot);
            position();
            focus();
        }
        if (pane && theme !== JSON.stringify(options())) {
            theme = JSON.stringify(options());
            if (mounted) send({ op: "theme", ...options() });
            paint();
        }
    }
    new MutationObserver(connect).observe(html, {
        subtree: true, childList: true, attributes: true, attributeFilter: ["lang", "data-theme"]
    });
    window.addEventListener("resize", position);
    window.addEventListener("lily:project", connect);
    window.addEventListener("lily:code", event => {
        target = event.detail;
        connect();
        if (target) focus();
    });
    window.addEventListener("lily:source", ({ detail }) => {
        const f = files.get(detail.file);
        if (mounted && f && f.revision !== detail.revision) refresh(detail.file, false);
    });
    window.addEventListener("beforeunload", event => {
        if (Array.from(files.values()).some(f => f.dirty || f.writing)) {
            event.preventDefault();
            event.returnValue = "";
        }
    });
    connect();
})();
