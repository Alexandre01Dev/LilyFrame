// Run on a fresh demo page in a browser. Hold two responses to exercise edits and out-of-order refreshes.
(async () => {
    if (!["127.0.0.1", "localhost"].includes(location.hostname)) throw Error("Run on loopback only");
    const until = async (test, label) => {
        for (let i = 0; i < 250; i++) {
            if (test()) return;
            await new Promise(resolve => setTimeout(resolve, 20));
        }
        throw Error(label + " • " + document.body?.innerText);
    };
    const seen = text => document.body?.innerText.includes(text);
    await until(() => seen("0 notes on this server"), "expected a fresh demo");
    const original = window.fetch;
    const field = document.querySelector("#note");
    const button = document.querySelector("button");
    const form = document.querySelector("form");
    let writes = 0, releaseSave, releaseCount, reads = 0;
    window.fetch = async (path, options) => {
        const save = path === "/actions/notes" && ++writes === 1;
        const count = path === "/data/summary" && ++reads === 1;
        const response = await original(path, options);
        if (save) await new Promise(resolve => { releaseSave = resolve; });
        if (count) await new Promise(resolve => { releaseCount = resolve; });
        return response;
    };
    try {
        field.value = "First";
        button.click();
        button.click();
        form.requestSubmit();
        await until(() => releaseSave && seen("Saving…") && button.disabled, "pending UI");
        if (writes !== 1) throw Error("Duplicate submission");
        field.value = "Second";
        releaseSave();
        await until(() => releaseCount && seen("Saved #1") && !button.disabled, "first save");
        if (field.value !== "Second") throw Error("Overwrote newer draft");
        form.requestSubmit();
        await until(() => seen("Saved #2") && seen("2 notes on this server"), "second save");
        releaseCount();
        await new Promise(resolve => setTimeout(resolve, 150));
        if (field.value !== "" || !seen("2 notes on this server")) throw Error("Stale response");
        field.value = "  ";
        button.click();
        await until(() => seen("Enter 1 to 200 characters.") && !button.disabled, "error recovery");
        if (field.value !== "  " || writes !== 3) throw Error("Lost invalid draft or repeated a write");
        return "ok   pending, duplicate submit, newer edits, keyboard form submit, stale reads and recovery";
    } finally {
        window.fetch = original;
        releaseSave?.();
        releaseCount?.();
    }
})()
