// A deliberately small line grammar. Reject unsupported operations before emitting any code.
const ident = /^[A-Za-z][A-Za-z0-9_]*$/;
const scalars = { String: "string", Int: "integer", Bool: "boolean" };
const verb = /^(get|post|put|patch|delete)$/;
const ensure = (ok, message) => { if (!ok) throw Error(message); };
const name = value => {
    ensure(typeof value === "string" && ident.test(value) &&
        !/^(?:this|class|export|record|role|return|var|fun|import|include|const|init|transport|ctx|lily[A-Z].*)$/.test(value),
        "Unsupported identifier " + value);
    return value;
};
function fields(text) {
    if (!text.trim()) return [];
    return text.split(",").map(entry => {
        const parts = entry.trim().split(/\s*:\s*/);
        ensure(parts.length === 2, "Expected name: Type in " + entry);
        return { name: name(parts[0]), type: name(parts[1]) };
    });
}
function parse(text) {
    const records = [], operations = [];
    let api, closed = false;
    for (const [i, line] of text.split(/\r?\n/).entries()) {
        const s = line.trim();
        if (!s || s.startsWith("//")) continue;
        const rec = /^record (\w+)\s*\{([^{}]*)\}$/.exec(s);
        const head = /^class (\w+)\s*\{$/.exec(s);
        const op = /^http (\w+) "([^"]+)" (\w+)\(([^()]*)\)\s*:\s*(\w+);$/.exec(s);
        if (!api && rec) records.push({ name: rec[1], fields: fields(rec[2]) });
        else if (!api && head) api = head[1];
        else if (api && !closed && s === "}") closed = true;
        else if (api && !closed && op) {
            operations.push({ method: op[1], path: op[2], name: op[3], args: fields(op[4]), output: op[5] });
        } else throw Error("Line " + (i + 1) + ": expected a record, class or HTTP declaration");
    }
    ensure(closed, "Missing class or closing brace");
    return { api, records, operations };
}
function openApi(doc, api) {
    ensure(/^3\./.test(doc.openapi), "Expected OpenAPI 3 JSON");
    const ref = schema => {
        const item = /^#\/components\/schemas\/(\w+)$/.exec(schema?.$ref);
        ensure(item, "Expected a local component schema reference");
        return item[1];
    };
    const convert = schema => {
        ensure(!schema?.nullable && !schema?.enum && !schema?.oneOf && !schema?.allOf, "Unsupported nullable, enum or union type");
        const scalar = Object.keys(scalars).find(key => scalars[key] === schema?.type);
        ensure(scalar, "Expected a string, integer or boolean");
        return scalar;
    };
    const operations = [];
    for (const [path, methods] of Object.entries(doc.paths)) {
        for (const [method, op] of Object.entries(methods)) {
            ensure(verb.test(method), "Unsupported path entry " + method);
            const args = (op.parameters ?? []).map(p => {
                ensure(p.in === "path" && p.required && path.split("/").includes("{" + p.name + "}"), "Only required path parameters are supported");
                return { name: p.name, type: convert(p.schema) };
            });
            if (op.requestBody) {
                ensure(op.requestBody.required, "Only required JSON bodies are supported");
                args.push({ name: "input", type: ref(op.requestBody.content?.["application/json"]?.schema) });
            }
            const success = Object.keys(op.responses).filter(code => /^2\d\d$/.test(code));
            ensure(success.length === 1, "Expected one successful JSON response");
            const output = ref(op.responses[success[0]].content?.["application/json"]?.schema);
            operations.push({ method, path, name: op.operationId, args, output });
        }
    }
    const records = [...new Set(operations.flatMap(op => [op.output, ...op.args.map(a => a.type).filter(t => !Object.hasOwn(scalars, t))]))].map(id => {
        const s = doc.components.schemas[id];
        ensure(s?.type === "object" && !s.nullable && !s.allOf && !s.oneOf, "Expected a flat object: " + id);
        return { name: id, fields: Object.entries(s.properties).map(([field, schema]) => {
            ensure(s.required?.includes(field), "Optional field " + field + " is unsupported");
            return { name: field, type: convert(schema) };
        }) };
    });
    return { api, records, operations };
}
export function contract(source, className) {
    const result = className ? openApi(JSON.parse(source), className) : parse(source);
    const unique = (values, message) => ensure(values.length === new Set(values).size, message);
    const { api, records, operations } = result;
    const types = records.map(r => name(r.name));
    unique([name(api), ...Object.keys(scalars), ...types], "Duplicate type");
    for (const r of records) {
        ensure(r.fields.length && r.fields.every(f => Object.hasOwn(scalars, f.type)), "Expected scalar fields in " + r.name);
        unique(r.fields.map(f => name(f.name)), "Duplicate field");
    }
    ensure(operations.length, "Empty API");
    unique(operations.map(o => name(o.name).toLowerCase()), "Duplicate operation");
    unique(operations.map(o => o.method + " " + o.path.replace(/\{\w+\}/g, "{}")), "Duplicate route");
    for (const op of operations) {
        ensure(op.name !== "transport" && verb.test(op.method) && types.includes(op.output), "Unsupported verb or output for " + op.name);
        ensure(/^(?:\/(?:[A-Za-z0-9_-]+|\{\w+\}))+$/.test(op.path), "Invalid path " + op.path);
        const keys = [...op.path.matchAll(/\{(\w+)\}/g)].map(m => m[1]);
        unique(keys, "Repeated path parameter");
        unique(op.args.map(a => name(a.name)), "Repeated argument");
        op.params = op.args.filter(a => keys.includes(a.name));
        ensure(op.params.length === keys.length && op.params.every(a => ["String", "Int"].includes(a.type)), "Path parameter mismatch: " + op.path);
        const bodies = op.args.filter(a => !keys.includes(a.name));
        ensure(bodies.length <= 1 && (!bodies.length || (!["get", "delete"].includes(op.method) && types.includes(bodies[0].type))),
            "Expected at most one record body on POST, PUT or PATCH");
        op.body = bodies[0];
    }
    return result;
}
