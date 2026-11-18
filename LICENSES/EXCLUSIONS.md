# LilyFrame and Unbound · scope and exclusions

This is the exception list for the licensing choices in the top-level LICENSE. Paths are relative to the source repository even when this file travels inside a package.

## Included by default

Unless an exception below applies, all first-party LilyFrame subprojects, including new ones, share the same three licensing choices. This includes LilyFrame Studio, the engine, compiler, MOSS, FrogLight, Embed, bindings, graphics and server packages, first-party examples, tools and documentation.

**Unbound is included.** The policy covers the launcher and its Electron, Tauri, CEF and WebView2 adapters, Scalpel, Unbound Web and Unbound Browser, and first-party code in their web, native and WebAssembly builds. It also covers first-party LilyFrame packages shipped through Froglet that carry this notice. A separate repository joins this policy by shipping the same terms for its own covered code.

## Exceptions

| Path or component | Terms that apply instead |
| --- | --- |
| LilyFrame `native/froglight/shared-host/**` (where present) | MIT, as stated in that directory's LICENSE-MIT. |
| LilyFrame `site/documentation/tools/**` | MPL-2.0, as stated in that directory's LICENSE. |
| LilyFrame Nano, including the prototype, its firmware and demo payloads such as `site/nano/thermostat.wasm` | Reserved. No rights to these components are granted by the three LilyFrame options. Any public demonstration requires separate authorisation. |
| Froglet `Packages/lilyframe/legacy/**` and earlier standalone releases | Keep the notices supplied with those versions, including any MIT grants. |
| Third-party code, data, fonts, media, dependencies and components carrying a different licence, wherever copied | Their respective licences and notices, including any applicable source and attribution requirements. |

Examples include `native/vendor/`, the JavaScript bridge's vendored components, the Public Suffix List in Unbound Electron (MPL-2.0), and fonts supplied with their own notices, including those in `site/unbound/gl/fonts/`. Check the exact files shipped. A library does not acquire LilyFrame's terms by being linked, bundled or renamed.

## Separate works and earlier rights

Froglet itself, FrogEngine, Ribbit, third-party runtimes, external SDKs and applications opened with Unbound are not licensed by this notice. Running the tools does not transfer ownership of user code, pages or data. Check any covered code or assets actually incorporated in a distributed output.

Prior grants remain in force for the material they cover. A contribution available solely under an open source licence cannot be offered under the proprietary routes without additional rights. If a file's provenance or redistribution rights are unclear, resolve them before including it in a release.

## Earlier copies

If you previously received a copy under MIT or another licence, the terms of that copy are unaffected. Retain the original notices when redistributing material under those earlier grants. This paragraph grants no new MIT permission for the first-party code in this edition. The separately licensed components listed above keep their own terms.
