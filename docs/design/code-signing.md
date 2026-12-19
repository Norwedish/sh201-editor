# Code signing (Open Question 10)

**Question:** what does signing the Windows installer cost, what are the options for an open-source project, and what does each change for users? Researched on 2026-12-19, before the first release (Checkpoint E). The spec says never to buy a certificate without a new decision.

**The owner's decision (2026-12-19):** the releases stay unsigned, with `SHA256SUMS` and build attestations (`docs/releasing.md`).
- **Why:** signing would mainly help users with Smart App Control on. SmartScreen would keep warning until a niche app like this builds reputation, and the checksums and attestations already show where a file came from.
- **Later:** if users ask for signing, SignPath Foundation is the first option (step 3 below). After v0.1.0, the project meets its condition of an earlier release.

## What signing changes

What changes for the editor, its installer and `sh201-usb-setup.exe`:

| | Unsigned (now) | Signed with a trusted certificate |
|---|---|---|
| **SmartScreen** on a download | "Windows protected your PC"; More info → Run anyway | Still warns at first, but names the publisher. The warning goes once the file or the certificate has enough reputation: "several weeks and hundreds of clean installs" ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)). Signing every release with the same certificate carries reputation across releases |
| **Smart App Control** | Blocks the installer; the user can only turn SAC off | Allowed. SAC trusts a file signed with a certificate from a CA in Microsoft's Trusted Root Program ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/code-signing-for-smart-app-control)). It checks every executable, so the editor and the helper need signing too, not only the installer |
| **UAC prompt** of the installer and the USB setup | "Unknown publisher" | The publisher's name |

- **EV certificates:** they no longer bypass SmartScreen. Since 2024 they build reputation like OV certificates, so paying for EV only for SmartScreen is not justified ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)).
- **Self-signed certificates:** they behave as no signature.
- **The biggest gain:** that Smart App Control no longer blocks the editor. SmartScreen's warning stays until a niche app like this builds reputation, which may take long.

## The options

| Option | Cost | Who | Publisher name in the signature | Signing in CI | Fit |
|---|---|---|---|---|---|
| **SignPath Foundation** | Free | Open-source projects that meet its conditions | "SignPath Foundation" | Yes: GitHub Actions, with a manual approval per release | Good, after the first release |
| **Certum Open Source Code Signing in the Cloud** | €49 per year ([Certum shop](https://shop.certum.eu/open-source-code-signing-on-simplysign.html), checked 2026-12-19) | A natural person, after an identity check | "Open Source Developer" and the owner's full name | Only through unofficial tools for its one-time codes | Possible, with drawbacks |
| **Azure Artifact Signing** | $9.99 per month | Individuals only in the USA and Canada; organisations in the EU and others ([Microsoft](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart)) | The validated legal name | Yes, the best supported | Only for an individual in the USA or Canada, or a registered business with its own domain |
| **OV certificate from another CA** | Typically $150–300 per year, with a hardware token or a cloud HSM | Individuals and organisations | The owner's name | Depends on the CA | Costly for what it adds over Certum |
| **Microsoft Store** | Free for individuals since 2025 | Anyone | Microsoft, for MSIX | — | An EXE installer must already be signed. MSIX would mean repackaging, and the elevated USB setup is unclear there |

### SignPath Foundation

[Its conditions](https://signpath.org/terms), against this project:
- **Met:**
  - an OSI licence (MIT OR Apache-2.0) with no proprietary parts;
  - a public repository whose binaries are built in CI (`release.yml`);
  - an uninstaller, and the USB setup announces its change and has an undo.
- **To do:**
  - a "Code signing policy" section on the README and the releases, with the attribution line, the team roles (the owner for all three) and a privacy statement (the editor sends nothing over the network);
  - MFA on GitHub and SignPath;
  - product name and version set in every signed binary's metadata.
- **Not met yet:**
  - "already released in the form that should be signed", so V1 ships unsigned first;
  - executables need "a certain verifiable reputation", and SignPath may refuse a new project with few users. There is no appeal.
- **Drawbacks:**
  - the signature names SignPath Foundation, not the owner;
  - every release needs a manual approval in SignPath;
  - the conditions can change, and the certificate can be revoked.

### Certum Open Source in the Cloud

- **Identity:** the certificate holds the owner's full name, prefixed with "Open Source Developer". Everyone who downloads the editor sees it, and the identity check needs an ID document.
- **Key:** it lives in Certum's SimplySign cloud. Logging in needs a one-time code from the SimplySign phone app.
- **Signing in CI:** only through unofficial tools that keep the one-time code's seed as a CI secret, such as the `ssign` crate or a Marketplace action. That is a new dependency and a high-value secret. The alternative is signing on the owner's PC, which means building the Windows release there too: Tauri signs the editor before it packs the installer.
- **Validity:** at most 459 days since 2026-02-27, so a yearly renewal with a new identity check.

## Recommendation

1. **V1 ships unsigned**, as the guides already explain: SmartScreen's More info → Run anyway, and Smart App Control.
2. **Free trust signals for V1:** a `SHA256SUMS` file in the release, and GitHub's own build attestations (`actions/attest-build-provenance`). With them anyone can check that a file came from this repository's workflow: `gh attestation verify <file> --repo Norwedish/sh201-editor`. Both are small workflow changes and cost nothing. The attestation action is GitHub's own, `actions/attest`, which GitHub recommends over `actions/attest-build-provenance` for new workflows.
3. **After the first release, apply to SignPath Foundation.** It costs nothing and keeps the owner's name out of the signature.
4. **If SignPath declines:** decide then between Certum (€49 per year, with the owner's name and a harder way of signing) and staying unsigned.

## How signing would be added

- **Tauri:** `bundle > windows > signCommand` in `src-tauri/tauri.installer.conf.json` runs a command for each file Tauri signs ([Tauri](https://v2.tauri.app/distribute/sign/windows/)).
  - SignPath works differently: the workflow uploads the unsigned files and gets them back signed. The editor and the helper must be signed before they go into the installer, so the Windows job would build in two steps.
  - Not checked yet: whether Tauri also signs the external binary `sh201-usb-setup.exe`. Otherwise the workflow signs it itself before the bundle step.
- **Linux:** the AppImage and the deb need no signature to install. The checksums and attestations of step 2 cover them too.
