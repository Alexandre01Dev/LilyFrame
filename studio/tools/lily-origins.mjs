// Who may give orders to lily-run. It can write files, build and run the open project, so it answers only a page of this
// machine: Studio's own addresses, or its port on the loopback. Any other address is named by the person who starts
// it, in LILY_RUN_ORIGINS. A name is compared whole: `127.example.com` begins like the loopback and is not it.

import net from "node:net";

const STUDIO_PORT = "8766";

/** This machine's own name or address, exactly: localhost, 127.0.0.0/8 or ::1. */
export function isLoopback(host) {
    const name = String(host).replace(/^\[|\]$/g, "").toLowerCase();
    if (name === "localhost" || name === "::1") { return true; }
    return net.isIPv4(name) && name.startsWith("127.");
}

/** Whether a page of `origin` may give orders. `known`: the origins that were named. */
export function allowedOrigin(origin, known) {
    if (known.includes(origin)) { return true; }
    try {
        const url = new URL(origin);
        return url.origin === origin && url.protocol === "http:" && url.port === STUDIO_PORT && isLoopback(url.hostname);
    } catch { return false; }
}

/** Whether a request's Host header names this machine. A site whose name was pointed at 127.0.0.1 sends its own name. */
export function allowedHost(host) {
    try {
        const url = new URL(`http://${host}`);
        return url.pathname === "/" && !url.username && isLoopback(url.hostname);
    } catch { return false; }
}
