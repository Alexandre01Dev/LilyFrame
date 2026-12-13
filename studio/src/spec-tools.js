// The web host supplies local downloads and textarea selection, both outside std.dom.
// Read the current control only on request. Drafts never travel over Studio's run channel.
(() => {
    const files = new Set(["spec.md", "plan.md", "ressources.md"]);
    function feedback(message = "") {
        const status = document.getElementById("spec-feedback");
        if (!status || status.textContent === message) return;
        const instructions = document.getElementById("spec-instructions");
        if (instructions) instructions.style.display = message ? "none" : "";
        status.textContent = message;
    }

    document.addEventListener("click", event => {
        const button = event.target.closest("#spec-download");
        if (!button || !files.has(button.dataset.file)) return;
        const editor = document.getElementById("spec-editor");
        if (!editor) return;
        const link = document.createElement("a");
        try {
            if (!("download" in link)) throw new Error("File downloads unavailable");
            const blob = new Blob([editor.value], { type: "text/markdown;charset=utf-8" });
            const url = URL.createObjectURL(blob);
            // Give the browser time to consume the URL before releasing its bytes.
            setTimeout(() => URL.revokeObjectURL(url), 30000);
            link.download = button.dataset.file;
            link.href = url;
            link.click();
            feedback();
        } catch {
            editor.focus();
            editor.select();
            feedback(button.dataset.fallback);
        }
    });

    document.addEventListener("input", event => {
        if (event.target.id === "spec-editor") feedback();
    });
    document.addEventListener("focusout", event => {
        if (event.target.id === "spec-editor") feedback();
    });

    document.addEventListener("focusin", event => {
        const editor = event.target;
        if (editor.id !== "spec-editor") return;
        feedback();
        const line = Number(editor.dataset.specLine);
        delete editor.dataset.specLine;
        if (!Number.isInteger(line) || line < 1) return;
        // Textarea values use LF. String indices and selection offsets both use UTF-16.
        const text = editor.value;
        let start = 0;
        for (let i = 1; i < line; i++) {
            const next = text.indexOf("\n", start);
            if (next < 0) return;
            start = next + 1;
        }
        const end = text.indexOf("\n", start);
        editor.setSelectionRange(start, end < 0 ? text.length : end);
    });
    document.documentElement.setAttribute("data-spec-tools", "");
})();
