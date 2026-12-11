# IntentCraft × ArtCraft Launcher — Compatibility & Integration Notes

**Audit scope:** IntentCraft workspace currently in `/home/user/intentcraft`; shallow checkout of `storytold/craft-launcher` at the inspected `main` HEAD. Ownership track selected: **Official ArtCraft app**. IntentCraft is not yet an approved catalog entry.

## Executive result

**Package compatibility:** Good for a first Windows test via the launcher's **Portable ZIP** package type. IntentCraft now has a Windows packaging script that emits `intentcraft-<version>-windows-x64-portable.zip`; the ZIP puts `intentcraft.exe` at its root. The local-mirror `xtask` computes `SHA256SUMS.txt` for successful packages; the GitHub workflow added here also publishes a checksum file.

**Launcher discovery:** Not ready yet. The checked-out launcher's local sync list does not contain `intentcraft`, and a local release feed by itself cannot add a new card: app identities are gated by the launcher's signed catalog. The current source accepts already-approved community apps (SolidCraft, MailCraft, NoteCraft); an unknown community app cannot be introduced merely by uploading a release. Community onboarding and identity changes require maintainer review and a launcher release, per the launcher's hosted-catalog policy.

**What was added to IntentCraft:**

- Windows binary name is now `intentcraft.exe` (rather than `intent-app.exe`).
- `packaging/windows/package.ps1` builds and emits the launcher's portable ZIP asset name.
- `.github/workflows/release.yml` builds that package on a `v*` tag and publishes it with `SHA256SUMS.txt`.
- The existing core tests still pass after the changes.

Only the Windows x64 artifact is scaffolded. This is the right first target for the current Windows development machine; MSI, macOS DMG, and Linux formats need their own platform packaging and signing work.

---

## 1. How the launcher actually finds, verifies, installs, and opens an app

### Discovery and identity

There are two different data planes:

1. **App catalog / identity** — the launcher bundles a signed hosted catalog snapshot. Its build script fetches the website's `launcher-catalog.toml` and signature, verifies them with a pinned Ed25519 public key, and generates the static `SUITE`/details/icon source used by the app. Runtime catalog refreshes are signed and identity-checked. For an existing app, the catalog pins its repository, publisher, bundle ID, and platform identities. A newly hosted official record is subject to the `storytold/<id>` / ArtCraft publisher policy; an unknown community record is rejected. See [the hosted-catalog design](https://github.com/storytold/craft-launcher/blob/main/docs/hosted-catalog.md) and its implementation in `crates/core/build.rs` and `crates/core/src/hosted_catalog.rs`.
2. **Release feed / assets** — the current signed release feed points the launcher to app releases; when local-mirror is enabled and a loopback base is set, the launcher instead asks the local mirror. Feed entries are matched against the app IDs and repositories already in the catalog. Local-mirror is a dev-only trust path, not a way to register an arbitrary app.

The launcher checkout's README documents `cargo xtask local sync`, `cargo xtask local serve`, the loopback-only `ARTCRAFT_LAUNCHER_DOWNLOAD_BASE`, and that local builds replace GitHub as the source while that variable is set. [README local-mirror instructions](https://github.com/storytold/craft-launcher#installing-your-own-builds)

### Asset names / platforms

The parser expects the general shape:

```text
<app-id>-<semver>-<os>-<arch>[-portable].<extension>
```

Examples in the code include Windows `...-windows-x64.msi`, Windows portable `...-windows-x64-portable.zip`, macOS `...-macos-universal.dmg`, and Linux `...-linux-x86_64.AppImage`. `PortableZip` is a first-class Windows package type. For a portable ZIP, the launcher expects the matching `<app-id>.exe` at the archive root. Source: [`crates/core/src/platform.rs`](https://github.com/storytold/craft-launcher/blob/main/crates/core/src/platform.rs) and [`crates/native/src/portable.rs`](https://github.com/storytold/craft-launcher/blob/main/crates/native/src/portable.rs).

### Checksum handling

- Published releases need `SHA256SUMS.txt` or per-asset SHA-256 metadata. Downloads are checked before installation.
- `cargo xtask local sync` hashes each packaged file and writes `SHA256SUMS.txt` itself; it then places `.complete`, notes, and the checksum file beside the assets. Do **not** add a checksum file to the `DIST` directory during local sync; the xtask generates it.
- The workflow in this project independently creates `SHA256SUMS.txt` for GitHub releases.

### Launching and signing consequences

- Windows portable launch/detection keys off the app ID/executable naming. The package now contains `intentcraft.exe`.
- macOS installs require the catalog's Developer ID team to match the signed `.app`; with no approved `mac_team`, the launcher can open an existing copy but will not install the DMG.
- MSI support also requires installer identity/publisher metadata. The first package intentionally avoids claiming an MSI publisher: it is a portable ZIP.
- The launcher project documents a distinction between ArtCraft-owned official releases and maintainer-owned community releases. A community app needs to be approved, with its actual repository pinned.

There is **no `craft-app.json` convention in the checked-out `main` source**. Do not build a release around an assumed descriptor: catalog admission here is through the signed, reviewed catalog path.

---

## 2. IntentCraft's current package setup

The package script is invoked by the launcher's Windows local-mirror xtask as `powershell -File packaging/windows/package.ps1`, with `DIST` set to a temporary output directory. The script reads the workspace version `0.1.0` (or `INTENTCRAFT_VERSION` for local every-commit builds), builds `intentcraft.exe`, and writes:

```text
intentcraft-0.1.0-windows-x64-portable.zip
```

The archive has the executable at the root, as the launcher requires. The release workflow runs on `v*` tags and adds the ZIP and `SHA256SUMS.txt` to the GitHub Release.

Before making a real public release:

- Put the project in its own GitHub repository at `storytold/intentcraft` and confirm the ArtCraft team controls it. The current workspace has no Git remote/repository yet.
- Keep the official identity consistent: app ID `intentcraft`, display name `IntentCraft`, publisher `ArtCraft`, default bundle ID `ai.storyteller.intentcraft`, and ArtCraft Developer ID team for macOS packages.
- Add a proper `LICENSE` file and app icon/metadata. The current prototype's `MIT OR Apache-2.0` declaration is not a substitute for shipping the actual license texts.
- Establish code signing for Windows/macOS before advertising verified installer packages. The current Windows portable workflow is unsigned.

---

## 3. Local-mirror testing: supported parts and current blocker

### Supported build/feed steps

The launcher’s `xtask/src/local.rs` currently hardcodes an `APPS` list of official Craft app IDs. `intentcraft` is not in that list. Also, `sync_one` skips a checkout unless it has a `.git` directory, reads its version from Cargo.toml, and invokes the platform `packaging/<os>/package.*` script. Thus, after the local launcher has been set up for the app, the project needs to be a Git checkout adjacent to the launcher (or passed via `--root`) and have the packaging script (now present).

For the user's Windows machine, the local source layout should be:

```text
C:\dev\craft-launcher\
C:\dev\intentcraft\       # this project; Cargo.toml at the root
```

The local-only `xtask/src/local.rs` change needed to build the package is to add this row to `APPS`:

```rust
("intentcraft", "IntentCraft"),
```

Then, from the launcher checkout:

```powershell
cargo xtask local sync --root .. --mirror ..\local-mirror --only intentcraft --no-pull
cargo xtask local serve --mirror ..\local-mirror
```

In another PowerShell window, from the launcher checkout:

```powershell
$env:ARTCRAFT_LAUNCHER_DOWNLOAD_BASE = 'http://127.0.0.1:8787/'
cargo run --release -p artcraft-launcher --features local-mirror
```

The launcher feature accepts only loopback HTTP for this override. Keep it local; never enable `local-mirror` in a published release build.

### Why those commands alone do not yet show an IntentCraft card

The local mirror supplies release versions and package URLs; it does not register app identities. The checked-out launcher generates its bundled `SUITE` from a signed catalog and refuses unknown community identities. `intentcraft` is not currently present in that catalog or the local-sync `APPS` list. Consequently, adding the row to `APPS` is necessary to package/sync but **not sufficient to make the app discoverable in the launcher UI**.

**Official path selected:** publish the repo at `storytold/intentcraft`, then have the ArtCraft catalog maintainers add the official row to the signed hosted catalog under the current policy (matching ID/repo/name/publisher/default bundle/team). The hosted-catalog docs state that a new official app record can be added without a launcher release if it satisfies those rules. Once it is in the signed catalog, local-mirror can test the package/update flow.

For an earlier private UI test, use a deliberately development-only signed catalog fixture or local launcher patch. Do not weaken `hosted_catalog::valid_record`, replace the production key in a submitted PR, or ship a build that accepts untrusted non-loopback feeds.

---

## 4. Likely contribution files in `storytold/craft-launcher`

For an app-admission PR, expect review to touch some combination of:

- `crates/core/src/hosted_catalog.rs` — schema validation and policy constraints for signed entries; do not relax the community identity checks casually.
- `docs/hosted-catalog.md` — document approved catalog policy/schema changes.
- `crates/core/build.rs` — signed catalog generation/build-time cache path, only if a new supported field or build rule is needed.
- `crates/core/src/catalog.rs` and generated catalog snapshot inputs — app type, pinned identity, and tests. The current `SUITE` is generated from the signed catalog; it is not simply a standalone hand-edited array.
- `crates/core/src/details.rs` and the hosted catalog's details data — app card/details content.
- `crates/ui-egui/src/i18n/*.tsv` — translated app tagline/card strings where required by the current catalog conventions.
- `README.md` and community-app attribution/licensing docs — roster, publisher, and icon/license credit.
- `crates/core/src/platform.rs`, `crates/native/src/detect.rs`, `crates/native/src/install.rs` — only if IntentCraft needs a new asset format or install identity behavior. The portable ZIP contract should avoid needing new installer code.
- `xtask/src/local.rs` — add an app to the developer local-build list if maintainers intend to support local-mirror builds for it. This file is not the public catalog.

The release feed itself is hosted data, while the launcher code validates and consumes it. The local-mirror feed generator is `xtask/src/local.rs`; release selection/checksum parsing lives in `crates/core/src/release.rs`; platform asset matching lives in `crates/core/src/platform.rs`; app installation is in `crates/native/src/install.rs`.

The current `main` README lists SolidCraft, MailCraft, and NoteCraft as community apps, and the hosted-catalog policy says community onboarding requires maintainer review and a launcher release. See [README](https://github.com/storytold/craft-launcher) and [hosted-catalog policy](https://github.com/storytold/craft-launcher/blob/main/docs/hosted-catalog.md).

---

## 5. Selected track: Official ArtCraft app

You selected the **official** track. The identity should be consistent end-to-end:

- Repository: `storytold/intentcraft`.
- Catalog ID: `intentcraft`; display name `IntentCraft`.
- Publisher: `ArtCraft`.
- Default app bundle ID: `ai.storyteller.intentcraft`.
- macOS install identity: ArtCraft's pinned Developer ID team.
- Windows first package: portable ZIP; no MSI publisher claim yet.

The existing hosted-catalog policy allows a new official record without a launcher release when it satisfies the official identity rules. The signed catalog itself is maintained/served through ArtCraft's catalog service; do not change the launcher's pinned key or disable signature checks to make a test entry appear. Once the official catalog record is published, a local launcher build can consume it; for offline or pre-publication UI testing, maintainers need to provide a development-only signed catalog fixture.

I prepared `IntentCraft_local_mirror.patch`, a one-line patch to the launcher `xtask/src/local.rs` app list. Apply it only to your local launcher checkout for development, or include it in a launcher PR if maintainers want local-mirror support for IntentCraft. The launcher checkout currently does **not** have this change.

### Local Windows build flow after the app has a Git checkout and catalog record

The app must be checked out beside the launcher, with a `.git` directory. From the IntentCraft repo, create the first local commit if this is a fresh source folder:

```powershell
git init
git add .
git commit -m "Prepare IntentCraft for local launcher testing"
```

Place it as a sibling to `craft-launcher`, then apply the patch to the launcher checkout (or add its single line to `xtask/src/local.rs`). From the launcher root:

```powershell
cargo xtask local sync --root .. --mirror ..\local-mirror --only intentcraft --no-pull
cargo xtask local serve --mirror ..\local-mirror
```

In another PowerShell window, from the launcher root:

```powershell
$env:ARTCRAFT_LAUNCHER_DOWNLOAD_BASE = 'http://127.0.0.1:8787/'
cargo run --release -p artcraft-launcher --features local-mirror
```

`local sync` runs `packaging/windows/package.ps1`, puts the portable ZIP in the mirror and creates its checksum. `local serve` supplies the mirror feed and binary downloads. If IntentCraft is not yet present in the signed launcher catalog, the package can be built and served but there will be no IntentCraft card to install; catalog admission is the gating step, not packaging.

### Likely PR split

1. **IntentCraft repo PR:** this package workflow, the app release assets/checksums, version/tag discipline, actual license/icon, and signed platform builds.
2. **Catalog/service PR:** add the official app row to ArtCraft's signed hosted catalog and release discovery.
3. **Launcher PR:** add the local-mirror `APPS` row and any required localization/details/tests. The current official identity path should not require new installer logic for portable ZIPs.
