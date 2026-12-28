import { test } from "node:test";
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import { contract } from "../../../packages/lilyframe/rest/schema.mjs";

const notes = readFileSync("notes.lily", "utf8");
test("a class describes routes and typed parameters", () => {
    const api = contract(notes);
    assert.deepEqual(api.operations[0].params, [{ name: "id", type: "Int" }]);
    assert.equal(api.operations[2].body.type, "NoteInput");
    for (const [part, invalid] of [
        ["{id}", "{other}"], ["{id}", "{id}/{id}"], ["{id}", "../{id}"],
        ["http get", "http CONNECT"], ["count()", "find()"], ["id: Int)", "id: Summary)"],
        ["text: String", "text: Int, text: String"], ["http post", "http get"],
        ["/data/summary", "/notes/{item}"], ["class NotesApi", "class NotesApi!"]
    ]) assert.throws(() => contract(notes.replace(part, invalid)), invalid);
});
test("unsupported OpenAPI parameters cannot disappear silently", () => {
    const spec = readFileSync("tests/catalog.openapi.json", "utf8");
    assert.throws(() => contract(spec.replace('"in": "path"', '"in": "query"'), "Catalog"));
    assert.throws(() => contract(spec.replace('"required": ["title", "active"]', '"required": ["title"]'), "Catalog"));
    assert.throws(() => contract(spec, "A()"));
});
