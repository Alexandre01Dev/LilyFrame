// Install before the Froglet app boots. Preserve the host's other message channels.
(() => {
    const host = globalThis.froglet ??= {};
    if (host.lilyActions) return;
    const forward = host.send?.bind(host);
    const pending = new Map();
    const answer = (id, status, body) => {
        dispatchEvent(new MessageEvent("lily-answer", { data: `${id} ${status} ${body}` }));
    };
    async function request(method, data) {
        const match = /^(\d+) (\S+) ([\s\S]*)$/.exec(data);
        if (!match) return;
        const [, id, path, body] = match;
        if (!/^\/[A-Za-z0-9_-]+(?:\/[A-Za-z0-9_-]+)*$/.test(path)) {
            answer(id, 0, "");
            return;
        }
        const ctrl = new AbortController();
        pending.set(id, ctrl);
        const timer = setTimeout(() => ctrl.abort(), 15000);
        let status = 0, result = "";
        try {
            const response = await fetch(path, {
                method, mode: "same-origin", credentials: "same-origin", redirect: "error",
                headers: method === "GET" ? { Accept: "application/json" } :
                    { "Content-Type": "application/json", Accept: "application/json" },
                body: method === "GET" ? undefined : body, signal: ctrl.signal
            });
            result = await response.text();
            status = response.status;
        } catch {
            // A timeout, cancellation or transport failure is distinguishable from any HTTP status.
        } finally {
            pending.delete(id);
            clearTimeout(timer);
        }
        answer(id, status, result);
    }
    host.send = (channel, payload) => {
        if (channel === "lily-action") return void request("POST", payload);
        if (channel === "lily-loader") return void request("GET", payload);
        return forward?.(channel, payload);
    };
    host.lilyActions = { cancelAll() { for (const ctrl of pending.values()) ctrl.abort(); } };
    addEventListener("pagehide", host.lilyActions.cancelAll);
})();
