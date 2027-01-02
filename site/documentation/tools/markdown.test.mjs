// Run from site/documentation with node --test tools/markdown.test.mjs.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { hash } from "./cache.mjs";
import { readExample } from "./examples.mjs";
import { markdown, markdownExample } from "./markdown.mjs";

const site = fileURLToPath(new URL("../", import.meta.url));
const pages = { wordsOf: () => "en", locales: { say: (_, name) => name }, title: (id) => id, written: () => true };
const render = (id, example) => markdown(id, { html: '<article><figure data-example="demo"></figure></article>' }, { pages, example: () => example, address: "" });

for (const id of ["learn/18-identity", "learn/27-web", "reference/host/manifest", "guides/fonts", "guides/memory", "guides/sound-video", "reference/html/media"]) {
    test("Markdown has every download by its local name in " + id, () => {
        for (const language of ["en", "fr"]) {
            const found = readExample(site, id + "@" + language);
            assert.deepEqual(found.problems, []);
            const files = new Map();
            const readable = markdownExample(found, (base, bytes) => {
                const to = "../shared/" + hash(bytes) + "-" + base;
                files.set(to, bytes);
                return to;
            });
            const text = render(id, readable);
            const links = [...text.matchAll(/\[`([^`]+)`\]\(([^)]+)\)/g)];
            const assets = (found.sides ?? [found]).flatMap((side) => side.others);
            assert.ok(assets.length);
            assert.equal(links.length, assets.length);
            for (const [i, { name, data }] of assets.entries()) {
                assert.equal(links[i][1], found.meta.folder + "/" + name);
                assert.ok(files.get(links[i][2]).equals(Buffer.from(data, "base64")));
            }
            if (id === "guides/fonts") assert.match(text, /notes\/OFL\.txt/);
        }
    });
}

test("A binary edit invalidates cached Markdown and leaves the original example intact", () => {
    const found = readExample(site, "reference/host/manifest");
    const prepare = () => markdownExample(found, (_, bytes) => hash(bytes));
    const first = prepare();
    assert.equal(hash(first), hash(prepare()));
    assert.ok(!JSON.stringify(first).includes(found.others[0].data));
    found.others[0].data = "AA==";
    assert.notEqual(hash(first), hash(prepare()));
});

test("An excerpt or window does not publish unused downloads", () => {
    const found = readExample(site, "guides/fonts");
    markdownExample({ ...found, form: "window" }, assert.fail);
    markdownExample({ ...found, piece: "```css\nbody {}" }, assert.fail);
});

