<!-- The text of each draft release (docs/releasing.md). Describe the changes above the install notes, then publish. -->

## Install

**Windows 11 (x64):** run the `_x64-setup.exe` file. The [Windows guide](https://github.com/Norwedish/sh201-editor/blob/main/docs/setup-windows.md) explains every step.
- It installs for all users, so Windows asks for administrator permission.
- The installer is not code-signed. Windows SmartScreen may warn about an unknown publisher; choose "More info" and then "Run anyway".
- If the SH-201 is connected by USB and Windows has no driver for it, the installer offers to set up USB access. It uses Windows' own WinUSB driver, and Secure Boot and your other security settings stay on. You can undo it in the editor under Settings, and uninstalling the editor offers to undo it too.

**Linux (x86-64, Ubuntu 24.04 or newer, or a distribution based on it):** the [Linux guide](https://github.com/Norwedish/sh201-editor/blob/main/docs/setup-linux.md) explains every step.
- **The deb:** `sudo apt install ./sh201-editor_*_amd64.deb`
- **The AppImage:** make it executable (`chmod +x sh201-editor_*_amd64.AppImage`) and run it.
- The SH-201 needs no setup on Linux: connect it by USB and choose its MIDI port in the editor.

## Check a download

`SHA256SUMS` lists each file's SHA-256 checksum. Compare it with your download:
- **Windows (PowerShell):** `Get-FileHash .\sh201-editor_*_x64-setup.exe`
- **Linux:** `sha256sum -c SHA256SUMS --ignore-missing`

Each file also has a build attestation: proof, signed through GitHub, that this repository's release workflow built it. With the [GitHub CLI](https://cli.github.com/): `gh attestation verify <file> --repo Norwedish/sh201-editor`
