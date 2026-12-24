# Security

Piaz Sweep deletes files, sometimes as administrator, so security reports are taken seriously.

## Reporting a vulnerability

Please **do not open a public issue**. Report it privately through
[GitHub's security advisories](https://github.com/Benpiaz/piaz-sweep/security/advisories/new) with the steps
to reproduce and the version affected. You will get an answer within a few days, and credit in the release
notes if you want it.

These are of particular interest:

- a way past the protection rules in `crates/core/src/guard.rs`, so that a locked path can be deleted;
- a file or folder name that makes the app delete something else, follow a link, or run code in its window;
- anything that gains rights through **Run as administrator**;
- a way to make the app install something that is not a release of this project.

## What the app can and cannot do

- It uses the internet for one thing: asking this project's GitHub releases for a new version, when it starts and
  every six hours, and downloading it. Nothing about you or your files is sent. **Settings** turns that off.
  Buttons there open pages of this project in your browser. On Windows the window is drawn by Microsoft's WebView2, which updates itself.
- The window runs only the scripts that ship with the app (a strict content security policy), and can only
  call the commands listed in `crates/app/src/main.rs`.
- A new version is only installed if it carries a signature made with the key of this project for exactly that
  version. Run as administrator, the app does not install updates.
- Every path is checked against the protection rules in the engine right before it is deleted, independently
  of what the window allowed.
- Only its own settings (language, appearance, how to delete, updates) are stored. Scan results stay in memory.

## Supported versions

Only the latest release gets fixes.
