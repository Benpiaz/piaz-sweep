# Third-party notices

Piaz Sweep is licensed under [GPL-3.0-or-later](LICENSE). It contains or is built with the work below, under
its own terms.

## Bundled files

| What | Licence |
|---|---|
| [Inter](https://rsms.me/inter/) variable font, `ui/fonts/InterVariable.woff2`, © The Inter Project Authors | SIL Open Font License 1.1, text in [`ui/fonts/LICENSE.txt`](ui/fonts/LICENSE.txt) |

## Libraries compiled into the app

| Library | Licence |
|---|---|
| [Tauri](https://tauri.app) and its crates, © Tauri Programme within The Commons Conservancy | MIT or Apache-2.0 |
| [Rayon](https://github.com/rayon-rs/rayon) | MIT or Apache-2.0 |
| [Serde](https://serde.rs) and serde_json | MIT or Apache-2.0 |
| [webview2-com](https://github.com/wravery/webview2-rs) (Windows) | MIT |
| [windows-rs](https://github.com/microsoft/windows-rs) (Windows) | MIT or Apache-2.0 |
| [trash](https://github.com/Byron/trash-rs) (macOS) | MIT |
| [libc](https://github.com/rust-lang/libc) (macOS) | MIT or Apache-2.0 |

These bring further libraries of their own. `Cargo.lock` lists every one with its exact version;
`cargo tree -p piaz-sweep-app --format "{p} {l}"` prints them with their licences.

The layout of the space map follows the squarified treemap algorithm published by Mark Bruls, Kees Huizing and
Jarke J. van Wijk (2000).
