# 0011: Releases on GitHub, and an in-app updater as the only network access

- Status: accepted (the user's decision, 2026-10-05)
- Date: 2026-10-05
- Amended by ADR 0054: signatures go online too, to ask issuers and time servers.

## Context

AGENTS.md section 2 had a hard constraint: "Offline: no network access at runtime, no
telemetry, no update checks." The user asked for:

1. a release workflow, triggered by a version bump in `package.json`, that builds the app
   for Windows, Linux and macOS and attests the artifacts;
2. an update system: check GitHub releases in the background at every start; a floating
   notice offering "Don't ask again", "Not now" and "Update"; on Update, a download with a
   progress bar and an install that needs nothing more from the user; then an offer to
   restart.

The user chose (2026-10-05):

- to allow network access **for updates only**, with a Settings switch;
- "Don't ask again" skips **that version**: a later release is offered;
- signing: Tauri's updater signature and GitHub artifact attestation only. No Windows
  Authenticode or Apple notarization for now.

## Decision

1. **The only network access** is the update check and download, from Rust through
   `tauri-plugin-updater` (2.13.1). The check asks
   `https://github.com/pan4ratte/lectrix/releases/latest/download/latest.json`; the
   request carries the plugin's user agent and nothing about the user or their files. The
   webview stays offline: its CSP is unchanged, and it has no updater permission. It
   calls Lectrix's own commands in `src-tauri/src/update.rs`.
2. **When it checks:** once per start, after the startup documents are open. Not when
   Settings > "Check for updates when Lectrix starts" is off, not in debug builds and not
   with `LECTRIX_EPHEMERAL` (measurement and test runs). `LECTRIX_UPDATES=0` or `1` turns
   checks off or forces them on. Failures (offline, GitHub down) are logged and show
   nothing.

   *Amended 2026-10-07:* Help > Check for updates asks at any time the user picks it,
   whether or not the startup check is on, and offers a skipped version too, since the
   user asked. It says what it found: the notice for a newer release, a notification that
   Lectrix is up to date, or a plain error when GitHub can't be reached. In debug builds
   and with `LECTRIX_EPHEMERAL` it doesn't ask, and says that this copy doesn't check
   (`LECTRIX_UPDATES` overrides this as above). The Settings switch governs the startup
   check only, as its name says; the alternative, refusing a manual check while the
   switch is off, would answer an explicit request with a detour through Settings.

   *Amended 2026-10-08 (the user's request):* the automatic check asks GitHub once a day
   instead of at every start. App data keeps when GitHub last answered a check
   (`last_update_check`, automatic or from the Help menu, whatever it found); the check
   after startup asks only when a day has passed since then, or when the clock is earlier
   than that time (it was set back). While Lectrix stays open, the frontend asks Rust again
   every hour and Rust applies the same rule, so a window left open for days still checks
   daily, and soon after the computer wakes from sleep. A check that fails records nothing,
   so it is tried again at the next start or within the hour. The Settings switch is now
   "Check for updates automatically". Alternatives: a 24-hour timer in the webview alone
   (misses days when the computer sleeps, and checks again at every start); recording
   failed checks too (an offline start would put the check off for a whole day); checking
   only at startup when due (a window left open never checks).
3. **The notice** floats above the notifications, bottom right. It never takes focus and
   is announced politely. "Not now" hides it until the next start (*since 2026-10-08:*
   until the next day's check). "Don't ask again" stores that version in app data
   (`skipped_update`), and only that version is skipped.

   *Amended 2026-10-10:* the notice links to What's new for the changes the update
   brings. `latest.json`'s `notes`, which GitHub's generated release notes never filled
   (it held "Lectrix <version>"), carries the latest ten versions' part of
   `CHANGELOG.md`; Rust passes it on with the update found (`UpdateInfo.notes`), and the
   dialog shows the versions newer than the one running, with Update at the bottom. Ten
   versions cover a copy several updates behind while the file every check downloads stays
   a few kilobytes. It is in English: the changelog's translations ship with the app, so
   a version not installed yet has none. Alternatives: the release's description from
   GitHub's API (a second request, to another address, and one version only); the
   newest version's notes alone (a copy that skipped updates would miss what came
   between).

   *Amended 2026-12-18 (the user's request):* the notice is now a dialog, which shows
   checking, the newer release with its headline from the changelog, the download and the
   restart. So that a download doesn't hold up the window, Hide puts the dialog away
   while it goes on, and it comes back when it is done. The dialog waits for other
   dialogs, a presentation and full screen to end. "Don't ask again" is now a checkbox,
   "Don't ask again for future versions", for every later version and not only the one
   offered: it is the Settings switch "Check for updates automatically" turned
   off, so Settings turns it on again, and Help > Check for updates still asks. Skipping
   one version (`skipped_update`, `skip_update`) is gone. Alternatives: a setting of its
   own beside the switch (two switches for one thing: a check whose answer is never shown
   asks GitHub for nothing); the checkbox acting only with a button (Esc would drop it).
4. **Updating** downloads with progress (Stop cancels it). The plugin verifies the
   download against the public key in `tauri.conf.json` before anything is installed.
   - **macOS, Linux:** the new version is installed at once. The notice says so and offers
     Restart now or Later; the new version runs from the next start either way.
   - **Windows:** a program cannot replace itself while it runs, so the verified
     installer is kept in memory. Restart now asks about unsaved documents (as closing the
     window does), then runs the installer in passive mode (a small progress window, no
     questions) and the installer opens Lectrix again. Later hides the notice, and the
     installer runs when Lectrix closes, without reopening it. This is as close as
     Windows allows to "installed, then offered a restart".
   - An NSIS update runs the installer with `/UPDATE`. It now keeps the earlier PDF-file
     choice (ADR 0007): before this change, a passive update would have registered Lectrix
     for PDFs even if the user had declined. MSI upgrades keep feature states already.
5. **The app's version** comes from `package.json` (`tauri.conf.json` `"version":
   "../package.json"`), so a bump there is the whole release step. The Cargo workspace
   version is not used by the app.
6. **Release workflow** (`.github/workflows/release.yml`): it runs after CI passes on
   `main`, or by hand. If `v<version>` has no tag yet, it:
   - creates a draft release;
   - builds Windows x64 (NSIS and MSI), Linux x64 (AppImage, deb) and macOS on Apple
     Silicon and Intel (dmg and the updater's `.app.tar.gz`), with
     `src-tauri/tauri.release.conf.json` turning on the signed update bundles;
   - attests every installer with `actions/attest-build-provenance`;
   - writes `latest.json` itself (`.github/scripts/release-assets.mjs`), so parallel
     builds cannot overwrite each other's entries;
   - publishes the release, which creates the tag.

   *Amended 2026-10-10:* the release's description is the version's part of
   `CHANGELOG.md` (`.github/scripts/release-notes.mjs`), written for users, instead of
   GitHub's generated list of commits and pull requests. The workflow fails when the
   version has no heading there, or when changes are still listed under `## Unreleased`.

   *Amended 2026-10-11 (the user's request):* the updater's `.sig` files are no longer
   uploaded to the release, which lists the installers and `latest.json` only. The
   updater reads each signature from `latest.json`, and nothing read the files.

   The updater key lives in the `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets (`docs/releasing.md`). Ordinary CI builds
   don't need it: they don't make update bundles.
7. **Versions and pre-releases.** Lectrix starts at `1.0.0-beta.1` (the user's choice,
   2026-10-05). A pre-release must end in a number, because MSI versions are numbers
   only: `npm run bundle` (`.github/scripts/msi-version.mjs`) gives the MSI
   `1.0.0-beta.N` as `1.0.0.N` and `1.0.0` as `1.0.0`. Windows Installer compares only the
   first three fields, and Tauri's MSI allows same-version upgrades, so 1.0.0 replaces its
   betas. Plain `tauri build` fails on a pre-release version for that reason; CI, the
   Release workflow and local installer builds use `npm run bundle`. Betas are published
   as ordinary releases, not GitHub pre-releases, because the updater reads
   `releases/latest`, which skips pre-releases.

   *Amended 2026-10-13:* the MSI is no longer made (ADR 0020), and with it go the MSI
   version, `msi-version.mjs` and the rule that a pre-release ends in a number.
   `npm run bundle` is plain `tauri build`. The Windows build in point 6 is the NSIS
   installer alone, and a copy installed from the MSI updates through it.
8. **Linux packages** are the AppImage (which the updater replaces) and a deb, plus an
   rpm for final versions only: an rpm version cannot contain `-`, and a pre-release
   version does (`src-tauri/tauri.linux.conf.json` leaves rpm out; the Release workflow
   adds it when the version has no pre-release part).
9. **macOS builds are ad-hoc signed** (`signingIdentity: "-"`), which Apple Silicon
   requires for the app to run at all. They are not notarized.

## Consequences

- Lectrix contacts github.com once per start unless the user turns that off. The About
  dialog still shows the source address instead of opening it.

  *Amended 2026-10-07:* at the user's request, About's "Source code on GitHub" button
  opens the repository, and the author's name their GitHub profile, in the default browser (`Platform::open_web_page`: ShellExecuteW
  on Windows, `open` or `xdg-open` elsewhere; no new dependency). It is the browser that
  goes online, not Lectrix, and only when the user presses one; the command takes which
  page (`WebPage`), not an address, so the webview cannot have any other page opened. Considered:
  `tauri-plugin-opener` (a dependency for one call) and keeping the Copy button (what
  the user asked to replace).
- Losing the private key or its password means installed copies refuse every later
  update: users would have to reinstall by hand. Back both up.
- Without Authenticode, SmartScreen warns when people first run a downloaded installer.
  Without notarization, macOS blocks the first launch until it is allowed in System
  Settings > Privacy & Security. Updates installed by the app are not affected. Either
  kind of signing can be added to the workflow later without changing the updater.
- Linux and macOS builds are released but only built and unit-tested in CI. They have no
  end-to-end or interop runs (docs/status.md, platform gaps).
- The Linux build is made on Ubuntu 24.04, so its AppImage needs glibc 2.39 or later.
- New dependencies: `tauri-plugin-updater` and what it brings (reqwest, rustls with ring,
  rustls-platform-verifier for the system's certificate store, minisign-verify, zip and
  tar), all MIT, Apache-2.0, ISC or BSD.

## Alternatives considered

- **`tauri-apps/tauri-action`** for building and uploading: convenient, but its
  `latest.json` is merged by each matrix job in turn, and parallel jobs can overwrite each
  other's entries. Writing the manifest once, after every build, is deterministic.
- **Installing on Windows straight after the download:** the app would close without
  warning, possibly in the middle of work. Asking first matches how closing the window
  behaves.
- **The updater's JavaScript API** (`@tauri-apps/plugin-updater`): it would give the
  webview network-capable permissions. Rust commands keep the webview's surface as small
  as it was.
- **Checking periodically while the app runs:** not requested, and every request is one
  more reason for the app to go online.
- **Triggering on every push that changes `package.json`, without waiting for CI:** it
  could release a commit that fails tests.
