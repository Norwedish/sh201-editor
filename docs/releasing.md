# Releasing

The release workflow, `.github/workflows/release.yml` (Task 26), builds the installers:

| Platform | Files | Built on |
|---|---|---|
| Windows 11, x64 | `sh201-editor_<version>_x64-setup.exe` (NSIS) | `windows-latest` |
| Linux, x86-64, Ubuntu 24.04 or newer | `sh201-editor_<version>_amd64.AppImage` and `sh201-editor_<version>_amd64.deb` | `ubuntu-24.04` |

A build only runs on systems with the same glibc as the one it was built on, or a newer one. That is why the Linux packages need Ubuntu 24.04 or newer (the owner's choice of 2026-12-16).

## A test build

1. Start the workflow by hand: on GitHub, Actions → Release → Run workflow, on `main`. Or run `gh workflow run release.yml`.
2. The files appear as the run's artifacts, `windows-installer`, `linux-packages` and `checksums`, for 14 days. No release is made.

## A release

1. **Version:** set the new version in three places, and commit them with the lock files:
   - `Cargo.toml`, under `[workspace.package]`. Then run `cargo check`, which updates `Cargo.lock`.
   - `src-tauri/tauri.conf.json`.
   - `package.json`. `npm version <version> --no-git-tag-version` also updates `package-lock.json`.
2. **Test:** make a test build of that commit, and install it.
3. **Tag:** `git tag v<version>`, then `git push origin v<version>`.
4. **The workflow** checks that the tag matches all three versions (`tools/check-version.sh`), builds the files, and makes a draft release with them and `SHA256SUMS`. Its text comes from `docs/release-notes.md`.
5. **Publish:** check the draft on GitHub, describe the changes above the install notes, and publish it.

## Checksums and attestation

- **`SHA256SUMS`:** the job "Checksums and attestation" writes the SHA-256 checksum of every file, on test builds too.
- **Attestation:** the same job attests every file with GitHub's own `actions/attest`: a SLSA build provenance, signed through Sigstore, which names the repository, the workflow and the commit. Anyone can check a file with `gh attestation verify <file> --repo Norwedish/sh201-editor`. The repository lists its attestations at `github.com/Norwedish/sh201-editor/attestations`.
- **Why:** the files are not code-signed. Checksums and attestations cost nothing and show that a file came from this workflow (`docs/design/code-signing.md`, the owner's choice of 2026-12-19).

## What the Windows installer does

- **Per machine:** it installs into Program Files for all users. Only administrators can then change `sh201-usb-setup.exe`, which runs with administrator rights (`docs/design/winusb-setup.md`).
- **The helper:**
  - The workflow builds `sh201-usb-setup.exe` and copies it to `src-tauri/binaries/`, named after the target triple.
  - `src-tauri/tauri.installer.conf.json` adds it as an external binary, which Tauri installs next to the editor and removes again.
  - That file is only for the installer: Tauri wants every external binary at every `cargo build`, and CI's checks have none.
- **The USB setup** (`src-tauri/windows/hooks.nsh`):
  - **Setup:** after installing, it offers the setup when an SH-201 without a driver is connected, that is, when `sh201-usb-setup.exe --check` exits with 7.
  - **Undo:** before uninstalling, it offers the undo.
  - **Defaults:** Yes is the default in both. Silent (`/S`), passive (`/P`) and update runs never set up or undo anything.
- **No signature:** the installer and the editor are not code-signed. SmartScreen warns, and the UAC prompt says "Unknown publisher". After the first release, the project applies to SignPath Foundation for free signing (`docs/design/code-signing.md`).

## The Linux packages

- **The deb:** it installs `/usr/bin/sh201-editor` and a menu entry under Audio and Music. It depends on `libasound2`, which `libasound2t64` provides on Ubuntu 24.04 and newer, and on WebKitGTK 4.1 and GTK 3.
- **The AppImage:** it carries WebKitGTK and the other libraries itself, which makes it about 87 MB. Its runtime is AppImage's static type2 runtime, so it needs no `libfuse2`.
- **No setup:** the SH-201 needs none on Linux; the kernel's `snd-usb-audio` driver makes it an ALSA MIDI port.
