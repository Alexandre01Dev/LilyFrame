// The user's secrets, in the system's own keychain: never in a file of the project, a log or a page. The page can put a
// secret in and learn whether one is there; no route of the editor gives one back.
//
// macOS: the login keychain, through `security`, which is given the secret on its input and not on its command line
// (other programs can read those). Linux: the desktop's secret service, through `secret-tool`. Elsewhere the secret is
// kept in memory until the editor is closed, and `lasting` says so.

import { run } from "./compile.mjs";
import { fail } from "./files.mjs";

const SERVICE = "LilyFrame Studio";
const NAME = /^[A-Za-z0-9 ._/-]{1,200}$/;
const SECRET = /^[\x21\x23-\x26\x28-\x5b\x5d-\x7e]{1,2000}$/;

export class Keychain {
    constructor({ platform = process.platform, exec = run, service = SERVICE } = {}) {
        this.platform = platform;
        this.exec = exec;
        this.service = service;
        this.memory = new Map();
        this.lasting = platform === "darwin" || platform === "linux";
    }

    async set(name, secret) {
        if (!NAME.test(name)) { fail(400, "bad-name"); }
        if (typeof secret !== "string" || !SECRET.test(secret)) { fail(400, "bad-secret"); }
        if (this.platform === "darwin") {
            const r = await this.exec("/usr/bin/security", ["-i"], { input: `add-generic-password -U -a "${name}" -s "${this.service}" -w "${secret}"\n`, wait: 60000 });
            if (r.code !== 0 || /SecKeychain|error/i.test(r.err)) { fail(500, "keychain"); }
        } else if (this.platform === "linux") {
            const r = await this.exec("secret-tool", ["store", "--label", `${this.service}: ${name}`, "service", this.service, "account", name], { input: secret, wait: 60000 });
            if (r.code !== 0) {
                this.lasting = false;
                this.memory.set(name, secret);
            }
        } else { this.memory.set(name, secret); }
    }

    async get(name) {
        if (!NAME.test(name)) { return null; }
        if (this.memory.has(name)) { return this.memory.get(name); }
        const r = this.platform === "darwin" ? await this.exec("/usr/bin/security", ["find-generic-password", "-a", name, "-s", this.service, "-w"], { wait: 60000 })
            : this.platform === "linux" ? await this.exec("secret-tool", ["lookup", "service", this.service, "account", name], { wait: 60000 }) : { code: 1 };
        return r.code === 0 && r.out.trim() !== "" ? r.out.replace(/\n$/, "") : null;
    }

    /// Whether a secret is there, without reading it.
    async has(name) {
        if (this.memory.has(name)) { return true; }
        if (this.platform !== "darwin" || !NAME.test(name)) { return (await this.get(name)) !== null; }
        return (await this.exec("/usr/bin/security", ["find-generic-password", "-a", name, "-s", this.service], { wait: 15000 })).code === 0;
    }

    async remove(name) {
        this.memory.delete(name);
        if (!NAME.test(name)) { return; }
        if (this.platform === "darwin") { await this.exec("/usr/bin/security", ["delete-generic-password", "-a", name, "-s", this.service], { wait: 15000 }); }
        if (this.platform === "linux") { await this.exec("secret-tool", ["clear", "service", this.service, "account", name], { wait: 15000 }); }
    }
}
