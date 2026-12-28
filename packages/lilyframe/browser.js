// Install before the Froglet app boots. Preserve the host's other message channels.
(() => {
    const host = globalThis.froglet ??= {};
    if (host.lilyActions) return;
    const forward = host.send?.bind(host);
    const pending = new Map();
    const answer = (id, status, body) => {
        dispatchEvent(new MessageEvent("lily-answer", { data: `${id} ${status} ${body}` }));
    };
    const services = new Map();
    function connect(name, address) {
        const url = new URL(address);
        if (!/^[a-zA-Z0-9_-]+$/.test(name) || name === "local" || services.has(name) ||
            url.protocol !== "https:" || url.username || url.password || url.pathname !== "/" || url.search || url.hash)
            throw Error("Expected a unique service name and HTTPS origin");
        services.set(name, url.origin);
    }
    async function request(method, data, service = "local", rest = false) {
        const match = /^(\d+) (\S+) ([\s\S]*)$/.exec(data);
        if (!match) return;
        const [, id, path, body] = match;
        const target = path.split("?", 2);
        if (!/^\/[A-Za-z0-9_-]+(?:\/[A-Za-z0-9_-]+)*$/.test(target[0]) ||
            (target.length > 1 && (!rest || !/^[a-zA-Z0-9_&%=+.~-]+$/.test(target[1].replace(/[^\x00-\x7F]/gu, encodeURIComponent)) || path.indexOf("?") !== path.lastIndexOf("?")))) {
            answer(id, 0, "");
            return;
        }
        const external = service !== "local";
        if (external && !services.has(service)) return answer(id, 0, "");
        const url = external ? services.get(service) + path : path;
        const read = method === "GET" || (method === "DELETE" && !body);
        const ctrl = new AbortController();
        pending.set(id, ctrl);
        const timer = setTimeout(() => ctrl.abort(), 15000);
        let status = 0, result = "";
        try {
            const response = await fetch(url, {
                method, mode: external ? "cors" : "same-origin", credentials: external ? "omit" : "same-origin", redirect: "error",
                headers: read ? { Accept: "application/json" } :
                    { "Content-Type": "application/json", Accept: "application/json" },
                body: read ? undefined : body, signal: ctrl.signal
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
        const route = /^lily-rest:([a-zA-Z0-9_-]+):(GET|POST|PUT|PATCH|DELETE)$/.exec(channel);
        if (route) return void request(route[2], payload, route[1], true);
        return forward?.(channel, payload);
    };
    host.lilyActions = { connect, cancelAll() { for (const ctrl of pending.values()) ctrl.abort(); } };
    addEventListener("pagehide", host.lilyActions.cancelAll);
})();
