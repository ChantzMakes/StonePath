# Releasing StonePath

Installers for Windows, macOS and Linux are built by GitHub Actions
(`.github/workflows/release.yml`) when a version tag is pushed. Users get the new
version through the in-app updater once the release is **published** (decision D55).

## One-time setup: the update signing key

Updates are signed with a key pair. The app ships with the public key
(`plugins.updater.pubkey` in `app/src-tauri/tauri.conf.json`). The private key stays
with you and in a GitHub secret.

1. Make the key. StonePath's key has no password (decision D55): a password
   typed into a terminal prompt and into a GitHub secret can differ invisibly,
   and the release build can't ask for one.

   ```powershell
   cd app
   npx tauri signer generate --ci -w "$HOME\.tauri\stonepath.key"
   ```

2. Put the contents of `stonepath.key.pub` into `plugins.updater.pubkey`.
3. In GitHub ▸ the repo ▸ **Settings ▸ Secrets and variables ▸ Actions**, add:
   - `TAURI_SIGNING_PRIVATE_KEY`: the contents of `stonepath.key`, copied on the
     same PC with `Get-Content "$HOME\.tauri\stonepath.key" -Raw | Set-Clipboard`
   - no password secret (a key with a password would also need
     `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`)
4. Back up `stonepath.key` somewhere safe and private (a password manager).
   **If the key is lost, installed copies can never be updated again**; everyone would
   have to download a new installer by hand.

## Each release

1. Pick the version (`0.2.0`; semver: the third number for fixes only).
2. In `app/`: `npm version 0.2.0 --no-git-tag-version`. `app/package.json` is the
   only place the app version lives; `tauri.conf.json` reads it from there.
3. Add a `## 0.2.0` section at the top of `RELEASE_NOTES.md`, written for users. The
   release page and the in-app update dialog show it.
4. Commit, then tag and push:

   ```powershell
   git commit -am "Release 0.2.0"
   git tag v0.2.0
   git push origin main v0.2.0
   ```

5. Wait for the **Release** workflow (the first run takes longest, as it compiles
   OpenCASCADE on each platform; later runs use the cache). It creates a **draft**
   release with the installers, the signed update bundles and `latest.json`.
6. Try the draft's installers on at least one machine. Then **Publish release**. From
   that moment, installed copies see **Update available** on their next start.

A failed build leaves the draft incomplete; fix it, then re-run with
**Actions ▸ Release ▸ Run workflow** with the same tag (or delete the tag and draft and
start again). Never publish a release whose `latest.json` is missing platforms.

## What gets built

| Platform | Runner | Files | Updates itself |
|---|---|---|---|
| Windows x64 | `windows-latest` | NSIS `…_x64-setup.exe`, per-user install | Yes (installer runs passively) |
| macOS Apple silicon | `macos-latest` | `…_aarch64.dmg`, `.app.tar.gz` | Yes |
| macOS Intel | `macos-latest`, cross-compiled | `…_x64.dmg`, `.app.tar.gz` | Yes |
| Linux x64 | `ubuntu-22.04` | `…_amd64.AppImage`, `…_amd64.deb` | AppImage yes, .deb no |

All are built with `--features step` and `tauri.release.conf.json`, which turns on the
update bundles and ad-hoc signs the macOS app. Nothing is code-signed with a
certificate yet: Windows SmartScreen and macOS Gatekeeper warn on first open, and
`INSTALL.md` walks users past that. To add signing later, give the build step the
certificates (Apple: `APPLE_CERTIFICATE`, `APPLE_SIGNING_IDENTITY`, notarisation
credentials; Windows: a signing command in `bundle.windows.signCommand`) and drop the
`-` signing identity from `tauri.release.conf.json`.
