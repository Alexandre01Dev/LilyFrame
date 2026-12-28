// The page subscribes only after it has an authenticated session.
(() => {
    const host = globalThis.froglet ??= {};
    const forward = host.send?.bind(host);
    let source;
    host.send = (name, value) => {
        if (name === "lily-reload") return location.reload();
        if (name !== "lily-watch") return forward?.(name, value);
        if (source) source.close();
        if (!/^\/[A-Za-z0-9_-]+(?:\/[A-Za-z0-9_-]+)*$/.test(value)) return;
        let connected = false;
        source = new EventSource(value);
        source.onmessage = event => {
            // Recover mutations missed during disconnection by invalidating the current page.
            if (connected || event.data !== "ready") dispatchEvent(new MessageEvent("lily-change", { data: event.data }));
            connected = true;
        };
    };
    addEventListener("pagehide", () => { source?.close(); source = null; });
})();
