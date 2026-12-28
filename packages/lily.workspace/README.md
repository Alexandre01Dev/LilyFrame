# lily.workspace

This package holds the Flet layout rules shared by Ribbit and DreamNetwork. It has no renderer, filesystem dependency or transport. Each application owns its CSS, accessible controls, persistence and host permissions.

## Host contract

- `ordered(preference, available)` keeps the first occurrence of each known id and appends missing ones in host order. DreamNetwork uses it when opening a dashboard authored in Studio.
- `splitPosition(extent, requested, minimum)` clamps a divider. `dropZone(x, y, w, h)` selects the nearest edge in the outer quarter. Ribbit uses both in its actual docks and shares the hit test with the layout model.
- A `Registry` accepts host-defined slots such as `center`, `bottom` and `inspector`. Call `register(owner, Panel(...))` with a host-assigned owner id. The resulting id is scoped to the owner. Call `visible(slot, grants, preference)` on role changes, and `remove(owner)` on unload. The registry is available for hosts to adopt. It does not load extensions.
- Bind command identifiers to a local allowlist and check the permission again at dispatch time. Only pass trusted grants. Treat panel titles as text. Never interpret a command identifier as code, a filesystem path or a shell line.

## Synchronization

The two standalone builds use different package roots and can be copied to offline build machines. Run the following from this directory after editing the canonical module. The writer validates both destinations before writing and refuses to replace locally changed snapshots. Run the check in review.

```powershell
frog test --plain workspace_test.flet
node ./sync.mjs --write "$HOME/develop/ribbit" "$HOME/develop/dreamnetwork"
node ./sync.mjs --check "$HOME/develop/ribbit" "$HOME/develop/dreamnetwork"
```

## Web example

DreamNetwork can host the Ribbit frame in the trial service detail view. Set `DN_RIBBIT_EMBED` to the freshly compiled embed directory before running the dashboard's `site.mjs`. Its four assets are served on the same origin. The frame can provide a text snapshot on request or on save. Drafts are scoped to a service in memory. Only the console pin preference persists. The editor has no operation to deploy, run or change a service. Closing the page loses unsaved drafts.

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
