<div align="center">

<img src="crates/app/icons/128x128@2x.png" width="96" alt="Piaz Sweep icon">

# Piaz Sweep

**See what fills your drive, and clear it safely.**<br>
A fast, open source disk cleaner for Windows and macOS.

[![CI](https://github.com/Benpiaz/piaz-sweep/actions/workflows/ci.yml/badge.svg)](https://github.com/Benpiaz/piaz-sweep/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Benpiaz/piaz-sweep)](https://github.com/Benpiaz/piaz-sweep/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Benpiaz/piaz-sweep/total)](https://github.com/Benpiaz/piaz-sweep/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Windows | macOS](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-lightgrey)

[**Download**](#download) · [Features](#features) · [Is it safe?](#is-it-safe) · [Speed](#speed) · [Command line](#command-line) · [Contributing](CONTRIBUTING.md) · [Tiếng Việt](README.vi.md)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/map-dark.png">
    <img src="docs/screenshots/map-light.png" width="860" alt="The space map: every folder is a box, and the bigger the box, the more space it takes">
  </picture>
</p>

Your drive is full and you don't know why. Piaz Sweep reads the whole drive, shows where the space went,
and points out what can go: caches, build folders, old installers, things nobody has touched for a year.
You tick, you confirm, and only then does anything get deleted.

## Features

- **Suggestions, sorted by risk.** Temporary files, app and browser caches, `node_modules`, Rust and
  Xcode build folders, npm, pip, Cargo and Gradle caches, downloaded AI models, old installers, iPhone
  backups. Each group says what it is and what happens when you delete it.
- **Space map.** The whole drive as nested boxes, coloured by folder or by age. Double-click to go deeper.
- **Unused.** Large folders in which nothing has changed for a month, a year, or as long as you choose.
- **All folders, Largest files, Apps.** Browse everything, find that one 40 GB file, or see how much an
  app really takes across all the places it hides data.
- **Numbers you can trust.** Sizes are space on disk, and what you get back by deleting that item. Hard
  links are counted once, and links are never followed.
- **Recycle Bin first.** Move things to the Recycle Bin or Trash, or delete them permanently.
- **Private.** No account, no tracking. The only thing it uses the internet for is getting new versions from GitHub.
- **Up to date by itself.** A new version is downloaded in the background, checked, and installed when you close
  the app. You can turn that off in **Settings**.
- English and Vietnamese, light and dark, keyboard shortcuts.

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/suggest-dark.png">
        <img src="docs/screenshots/suggest-light.png" alt="Suggestions: 62.3 GB safe to delete in five groups">
      </picture>
      <p align="center"><b>Suggestions</b>: what can go, and how sure we are</p>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/confirm-dark.png">
        <img src="docs/screenshots/confirm-light.png" alt="The confirmation dialog lists every item before anything is deleted">
      </picture>
      <p align="center"><b>Confirm</b>: every item listed before anything happens</p>
    </td>
  </tr>
</table>

<sub>Screenshots show a made-up computer.</sub>

## Download

| System | File |
|---|---|
| **Windows 10/11** (64-bit) | [**PiazSweep-windows-x64-setup.exe**](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-windows-x64-setup.exe) |
| | [PiazSweep-windows-x64-portable.zip](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-windows-x64-portable.zip): no install, includes the command line |
| **macOS 11+**, Apple Silicon | [**PiazSweep-macos-arm64.dmg**](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-macos-arm64.dmg) |
| **macOS 11+**, Intel | [**PiazSweep-macos-x64.dmg**](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-macos-x64.dmg) |

**First start.** The builds are not signed with a paid certificate yet, so your system asks once:

- **Windows**: click **More info → Run anyway**.
- **macOS**: open the app once, then go to **System Settings → Privacy & Security** and click
  **Open Anyway**. To let it see every folder, allow it under **Full Disk Access** in the same place.

Every file is built by [GitHub Actions](.github/workflows/release.yml) from the source you see here. You
can check that yourself, with the [GitHub CLI](https://cli.github.com):

```sh
gh attestation verify PiazSweep-windows-x64-setup.exe --repo Benpiaz/piaz-sweep
```

## Is it safe?

A disk cleaner has to be careful, so this is how Piaz Sweep is built:

- **Nothing is deleted without you.** There is no automatic cleaning. You see the full list and confirm it.
- **System files are locked.** Windows, macOS system folders, drive roots, your home folder and its main
  folders, SSH keys and cloud credentials cannot be selected. The engine checks every path again right
  before deleting, whatever the window asked for. The rules are in
  [`guard.rs`](crates/core/src/guard.rs), with tests.
- **Links are never followed.** Deleting a folder that contains a junction or symlink removes the link,
  not what it points to.
- **"Safe" means it comes back.** Only things that apps and tools recreate by themselves are marked safe.
  Everything else says **Think first**, and why.

It can still delete files you wanted to keep if you select and confirm them. The software comes without
warranty; keep backups of what matters.

## Speed

| | Windows 11, i9-13900K | Mac mini, Apple Silicon |
|---|---|---|
| Whole drive | 4.7 million files in about 16 s | 966,000 files in 4.8 s |
| Memory while scanning | about 130 MB | 47 MB |
| Scrolling the lists | 60 frames per second | 60 frames per second |
| Installer | 2 MB | |

Measured in December 2026 on an otherwise quiet computer. On a busy one, scanning takes longer: the same
Windows machine needed 31 s for 3.6 million files while other work was running.
[How it works](docs/ARCHITECTURE.md) explains where the speed comes from.

## Command line

The portable zip and the macOS command line archive on the
[releases page](https://github.com/Benpiaz/piaz-sweep/releases/latest) contain `piaz-sweep`. It only
reads; it never deletes.

```sh
piaz-sweep scan                     # the system drive
piaz-sweep scan ~/Projects --top 5  # one folder, short
piaz-sweep scan D:\ --json          # for scripts
piaz-sweep drives                   # free space per drive
```

Or build it with Rust: `cargo install --git https://github.com/Benpiaz/piaz-sweep piaz-sweep-cli`.
It also builds and passes its tests on Linux.

## Build from source

You need [Rust](https://rustup.rs) and the Tauri CLI. There is no Node build step.

```sh
cargo install tauri-cli --version "^2" --locked
cd crates/app
cargo tauri dev      # run it
cargo tauri build    # make the installer
```

To work on the interface without building anything: `node tools/demo/serve.mjs` opens it in a browser with
a made-up computer behind it.

## Contributing

Bug reports, ideas, translations and pull requests are welcome, in English or Vietnamese. Start with
[CONTRIBUTING.md](CONTRIBUTING.md). A new language is one JSON file. Security problems go through
[SECURITY.md](SECURITY.md).

## Author

Made by **Ben Piaz**, who shares about AI, Claude Code and building products with AI:
[YouTube @benpiaz](https://www.youtube.com/@benpiaz) · [X @benpiazai](https://x.com/benpiazai).

Also by Ben: [**Piaz Switch**](https://github.com/Benpiaz/piaz-switch), to switch between Claude Code,
Codex and Cursor accounts in one click.

## License

[MIT](LICENSE). Use it, change it, share it, build it into your own work; just keep the copyright and
license text with it. Bundled font and libraries: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
