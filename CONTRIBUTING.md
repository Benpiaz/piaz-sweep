# Contributing

Thanks for helping. Bug reports, ideas, translations and pull requests are welcome, in English or
Vietnamese. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

By contributing you agree that your contribution is licensed under the project's
[MIT License](LICENSE).

## Reporting a bug

Open an [issue](https://github.com/Benpiaz/piaz-sweep/issues/new/choose) with your system, the version (in
**Settings**) and what you expected. Screenshots can show private folder names: cover them first. If Piaz
Sweep offered to delete something it should not have, use the **Unsafe suggestion** form; those come first.
Security problems go through [SECURITY.md](SECURITY.md) instead.

## Development

| Folder | What |
|---|---|
| `crates/core` | the engine: scanning, analysis, protection rules, deletion |
| `crates/cli` | the `piaz-sweep` command line, read-only |
| `crates/app` | the Tauri 2 desktop app |
| `ui` | the window: plain HTML, CSS and JavaScript, no build step |
| `locales` | translations, shared by engine and window |
| `tools/demo` | the window in a browser, with a made-up computer behind it |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how it fits together,
[docs/DESIGN.md](docs/DESIGN.md) how the interface should look and behave.

```sh
cd crates/app && cargo tauri dev         # the app
node tools/demo/serve.mjs                # only the interface, in a browser
cargo run -p piaz-sweep-cli -- selftest  # check the engine on your machine
```

Before opening a pull request, run what CI runs:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node --test "ui-test/*.test.mjs"         # Node 22 or later
```

If the interface changed, take new screenshots with `node tools/demo/serve.mjs --shots`.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat(app): …`,
`fix(core): …`), and user-visible changes get a line in [CHANGELOG.md](CHANGELOG.md).

## Changes that touch deletion

Deleting the wrong thing cannot be undone, so these get a closer look:

- Protection rules live in `crates/core/src/guard.rs`. A change needs a test for the path it affects, on
  the systems it affects.
- A new suggestion may be marked safe only if an app or tool recreates the data by itself, without the user
  losing settings, sign-ins or work. Say in the pull request how you know. When in doubt it is `CAUTION`.
- Never follow links, and never trust a path only because the window sent it.

## Adding a known cache location

Add a line to `KNOWN` in `crates/core/src/analyze.rs`: the group, the anchor folder, the path below it and
the label. An entry whose folder does not exist is skipped, so it costs nothing on other computers.

## Translating

The English text is the key. For a new language:

1. Copy `locales/vi.json` to `locales/<code>.json` and translate the values. Keep `{placeholders}`.
2. Add one line to `CATALOGS` in `crates/core/src/i18n.rs`.
3. Run `node --test "ui-test/*.test.mjs"`. `node ui-test/i18n.test.mjs --missing <code>` lists what is
   still to do.

## Releasing

Set `version` in the root `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, date the section in
`CHANGELOG.md`, then push a tag `vX.Y.Z`. The Release workflow builds the installers, attests where they were
built and publishes them with that section as notes. Running it by hand (**Actions → Release → Run
workflow**) builds everything and publishes nothing.

The release is signed for the app's own updater with `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Installed copies only accept that key, so losing it means that nobody gets
updates any more. In a fork, make your own with `cargo tauri signer generate` and put its public half and your
address in `crates/app/tauri.conf.json`.

For macOS a release also needs these six, to be signed with a Developer ID and notarized by Apple; a trial run
without them is signed ad hoc: `APPLE_CERTIFICATE` (the `.p12`, base64), `APPLE_CERTIFICATE_PASSWORD`,
`APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID`, `APPLE_ID`, `APPLE_PASSWORD` (an app-specific password).
