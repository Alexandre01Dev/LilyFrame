# LilyFrame packages for Froglet

Each folder contains a package with its own `project.pad`, README and licence. Start with the area your app needs.

| Task | Packages |
| --- | --- |
| Define an app, arrange panels and handle navigation | [lily.app](lily.app/README.md), [lily.workspace](lily.workspace/README.md), [lily.router](lily.router/README.md) |
| Share types and actions between client and server | [lilyframe](lilyframe/README.md), [lilyframe.backend](lilyframe.backend/README.md), [lilyframe.deploy](lilyframe.deploy/README.md) |
| Store data and manage access | [lilyframe.database](lilyframe.database/README.md), [lilyframe.orm](lilyframe.orm/README.md), [lilyframe.auth](lilyframe.auth/README.md), [lilyframe.cache](lilyframe.cache/README.md), [lilyframe.storage](lilyframe.storage/README.md) |
| Build and consume HTTP APIs | [lilyframe.http](lilyframe.http/README.md), [lilyframe.rest](lilyframe.rest/README.md), [lilyframe.crud](lilyframe.crud/README.md), [lilyframe.openapi](lilyframe.openapi/README.md) |
| Render forms and stream updates | [lilyframe.forms](lilyframe.forms/README.md), [lilyframe.ssr](lilyframe.ssr/README.md), [lilyframe.realtime](lilyframe.realtime/README.md), [lilyframe.websocket](lilyframe.websocket/README.md) |
| Create and draw scenes | [graphic.willow](graphic.willow/README.md), [lilyframe.willow](lilyframe.willow/README.md), [lilyframe.graphic](lilyframe.graphic/README.md) |
| Work with shaders and graphics backends | [engine.shader](engine.shader/README.md), [graphic.angle](graphic.angle/README.md), [lilyframe.webgl](lilyframe.webgl/README.md) |

To host a page inside a Froglet program, use the separate [lilyframe.embed binding](../bindings/froglet/package/README.md).

## License

LilyFrame offers [AGPL-3.0-only](../LICENSES/AGPL-3.0-only.txt), [Community](../LICENSES/Community.md) for eligible proprietary applications, or [Enterprise](../LICENSES/Enterprise.md) by written agreement. Check the [exclusions](../LICENSES/EXCLUSIONS.md) before redistributing a build.
