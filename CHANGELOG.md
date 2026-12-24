# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Piaz Sweep updates itself: it downloads a new version in the background, checks its signature and installs it
  when you close the app, or at once with **Restart now**. **Settings** has a switch to turn that off and a button
  to look right away. The portable version tells you when a new version is out.

### Changed

- The macOS app is signed with a Developer ID and notarized by Apple, so it opens without a detour through System
  Settings. If you had allowed Full Disk Access, macOS wants you to allow it once more; from then on it stays
  allowed across updates.
- To look for updates, the app now asks GitHub for the newest version when it starts and every six hours. It still sends
  nothing about you or your files.

## [1.0.2] - 2026-12-25

### Changed

- The macOS disk image opens right away and the Windows installer has one page less: neither asks you to accept
  the license any more. The license and the third-party notices are now installed with the app instead.

## [1.0.1] - 2026-12-24

### Changed

- Piaz Sweep is now under the MIT License instead of GPL-3.0-or-later. The app itself is unchanged.

## [1.0.0] - 2026-12-24

First public release.

### Added

- **Suggestions**: temporary files, app and developer caches, build folders, `node_modules`, Python
  environments, downloaded AI models, old installers and device backups, grouped and marked by risk.
- **Space map**: the whole drive as nested boxes, coloured by folder or by age, usable with mouse or keyboard.
- **Unused**, **All folders**, **Largest files** and **Apps** views.
- Delete to the Recycle Bin or Trash, or permanently, after a confirmation that lists every item.
- Protection rules that lock system folders, drive roots, the main folders of your home directory and
  credentials, checked again by the engine right before deleting.
- English and Vietnamese interface, light and dark appearance.
- `piaz-sweep` command line: `scan`, `drives` and `selftest`, with JSON output. It never deletes.
- Windows installer and portable zip, macOS disk images for Apple Silicon and Intel, all with build
  attestations.

[Unreleased]: https://github.com/Benpiaz/piaz-sweep/compare/v1.0.2...HEAD
[1.0.2]: https://github.com/Benpiaz/piaz-sweep/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/Benpiaz/piaz-sweep/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/Benpiaz/piaz-sweep/releases/tag/v1.0.0
