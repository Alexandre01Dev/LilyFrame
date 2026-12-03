// Makes scalpel-v4's steps.json from scalpel-v3's: the same recorded messages of the main process (theme, words,
// panes, views), each followed by a turn of the clock (v4's state is applied at the next flush, a timer of 0 ms), the
// events v4 has an element for (a tree picked, a measure chosen, a key), and the dumps. v3's pane drags are left out:
// v4 lays out the pane that has the keys only.
//   node mksteps.cjs
const fs = require("node:fs");
const path = require("node:path");

const v3 = JSON.parse(fs.readFileSync(path.join(__dirname, "../scalpel-v3/steps.json"), "utf8"));
const out = [];
for (const step of v3) {
    if (step.message) {
        out.push(step, { advance: 0 });
    } else if (step.dump) {
        out.push(step);
    } else if (step.advance !== undefined) {
        out.push(step);
    } else if (step.event === "keydown" && step.target === "body") {
        out.push(step);
    } else if (step.event === "click") {
        // v3 finds its elements by class; v4's carry the same data attributes on the element that listens.
        const pick = /\[data-pick="(\d+)"\]/.exec(step.target);
        const measure = /\[data-measure="([a-z]+)"\]/.exec(step.target);
        if (pick) out.push({ event: "click", target: `[data-pick="${pick[1]}"]` });
        else if (measure) out.push({ event: "click", target: `[data-measure="${measure[1]}"]` });
    }
}
// The theme chosen in the window, then the language asked for: what the page does itself.
out.push({ event: "click", target: "[data-theme=\"dark\"]" }, { advance: 0 }, { dump: true });
fs.writeFileSync(path.join(__dirname, "steps.json"), JSON.stringify(out) + "\n");
console.log(`${out.length} steps`);
