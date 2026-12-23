# Notes for coding agents

## Always release

The owner wants every finished change to ship. Once CI is green on the pull request:

1. Merge it into `main`.
2. Wait for the `Release` workflow to finish.
3. Check that the new release has `Tabesh-portable.exe` and `Tabesh-setup.exe`,
   and give the owner the link.

Do not merge if CI fails; report it instead.

## Release notes

`RELEASE_NOTES.md` is shown inside the app when it offers an update and on the About
page. Rewrite it in every change that ships: what is new for the user, in plain words,
under `## What's new` (English) and `## تازه‌ها` (Persian), one `- ` line per item.

## Versions

Releases count up one patch at a time (`0.3.x`, from the workflow run number). Do not
raise the major or minor version in `src-tauri/tauri.conf.json` unless the owner asks.

## Project

See `docs/ARCHITECTURE.md`. The owner writes in Persian. The app's default language
is English and Persian is the second; keep both complete in `ui/i18n.js`.
