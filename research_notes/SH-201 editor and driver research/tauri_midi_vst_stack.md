# Tauri + MIDI + VST3/CLAP stack for a cross-platform Roland SH-201 editor (Windows 11 + Linux)

Research date: 2026-12-13. Budget was ~15 tool calls, so several areas are only partly covered. Gaps are listed per section. Version numbers come from the crates.io and GitHub APIs queried on 2026-12-13.

## 1. Tauri version, Linux dependencies, and Web MIDI vs. Rust-backend MIDI

### Takeaway
Tauri 2.x is current (crate `tauri` 2.13.1 on crates.io). Linux builds need `libwebkit2gtk-4.1-dev`. Web MIDI is not available in Safari/WebKit-family engines according to the WebKit tracker (bug open, status NEW). So the Linux webview probably has no `navigator.requestMIDIAccess`, and MIDI/SysEx should be handled in the Rust backend (midir) and exposed to the UI over Tauri IPC.

### Cited Findings
- Latest `tauri` crate is 2.13.1 (updated 2026-12-13). `tauri-apps/tauri-action` latest release is `action-v1.0.0` (2026-06-29). — [crates.io API tauri](https://crates.io/api/v1/crates/tauri); [GitHub releases tauri-action](https://api.github.com/repos/tauri-apps/tauri-action/releases/latest)
- Debian/Ubuntu Linux build deps listed by the Tauri docs: `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`. — [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- Windows needs the MS C++ Build Tools and WebView2. WebView2 is preinstalled on Windows 10 1803+ and Windows 11. MSI builds need the VBSCRIPT optional Windows feature, which Microsoft is deprecating. — [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- Tauri uses WebKit via `webkit2gtk` on Linux. — [Tauri webview versions](https://v2.tauri.app/reference/webview-versions)
- The WebKit "Web MIDI API" master bug (107250) is still status NEW and unassigned. It notes Chrome and Edge support it. — [WebKit Bugzilla 107250](https://bugs.webkit.org/show_bug.cgi?id=107250)
- MDN marks the Web MIDI API as "Limited availability" (not Baseline). It needs a secure context and an explicit user permission. — [MDN Web MIDI API](https://developer.mozilla.org/en-US/docs/Web/API/Web_MIDI_API)
- Chromium-based browsers require a permission prompt for any Web MIDI use, and SysEx is requested with `requestMIDIAccess({sysex:true})`. — [Chrome for Developers](https://developer.chrome.com/blog/web-midi-permission-prompt)
- WebKitGTK lacks other desktop-web features: no WebUSB, and no DRM APIs. Linux webview capabilities differ from Chromium. — [betaflight-app issue 5863](https://github.com/betaflight/betaflight-app/issues/5863); [StackOverflow on DRM APIs](https://stackoverflow.com/questions/78480090/tauri-linux-platform-does-not-support-navigator-requestmediakeysystemaccess)
- Latest WebKitGTK series is 2.54 (announced 2026-09-16). — [WebKitGTK 2.54 highlights](https://webkitgtk.org/2026/09/16/webkitgtk-2.54-highlights.html)
- `tauri-plugin-midi` 0.3.1 (2026-10-21, MIT, Rust 1.90+) is a "WebMIDI-compatible plugin for Tauri". It is a small crate (~256 Rust lines), has about 7.7k downloads in total and was last released in 2026-10 (repo: specta-rs). — [crates.io API tauri-plugin-midi](https://crates.io/api/v1/crates/tauri-plugin-midi)
- The Tauri-recommended WebDriver route is WebdriverIO with `@wdio/tauri-service`, which supports Windows, Linux and macOS. — [Tauri WebDriver docs](https://v2.tauri.app/develop/tests/webdriver/)

### Inferences
- Because WebKit has no Web MIDI, a Web MIDI frontend would work on Windows (WebView2 is Chromium) and fail on Linux. A single backend implementation in Rust (midir) is the only way to get identical behaviour on both. (The WebView2 claim is unverified here; see Gaps.)
- `tauri-plugin-midi` could shim Web MIDI onto the Rust side. It is small, 0.x and single-maintainer, so it is a risk for a SysEx-heavy app. A custom `#[tauri::command]` layer (list ports, connect, send_sysex, event stream) over midir is simple and fully controllable.
- Security note: Tauri v2 uses a capability/permission model, so custom commands should be scoped in a capability file. (Not verified in this session; see docs at v2.tauri.app/security/.)

### Gaps
- I did not find a documented statement that WebView2 exposes Web MIDI inside Tauri, or whether it prompts. Not verified; test it directly if the Web MIDI route is ever considered.
- I did not find a specific GitHub issue "Tauri + Web MIDI + WebKitGTK". The conclusion rests on the WebKit bug tracker status. Verify empirically on a target Linux distro (`'requestMIDIAccess' in navigator`).
- Exact minimum WebKitGTK version required by Tauri 2.13 was not checked.

## 2. Rust MIDI crates, Windows backends, and reliable SysEx

### Takeaway
Use `midir` 0.11.2 (updated 2026-11-25). It supports ALSA on Linux, WinMM by default on Windows, an optional `winrt` feature, and an optional `winmidi2` feature for Windows MIDI Services (Windows 11 25H2+, 64-bit only). `midly` (0.5.3, last updated 2023-01) is useful for SMF files but not needed for live SysEx.

### Cited Findings
- midir backends: ALSA, WinMM, CoreMIDI, WinRT (`winrt` feature), Windows MIDI Services (`winmidi2` feature), Jack, Web MIDI, Android. Full SysEx support is claimed. — [midir README](https://raw.githubusercontent.com/Boddlnagg/midir/master/README.md)
- `winmidi2` requires Windows 11 25H2+, a 64-bit app, and Windows MIDI Services in normal (non-Legacy) mode. Until the API DLL ships in Windows (planned for 2027), the app must ship `Windows.Devices.Midi2.dll` and `.pri` next to the .exe. It cannot be combined with `winrt`. Virtual ports are not supported yet. — [midir README](https://raw.githubusercontent.com/Boddlnagg/midir/master/README.md)
- midir does not notify the app when ports are added, removed or renamed. The README warns not to poll in a tight loop or on the UI thread, and not to save port positions (save the id or name). — [midir README](https://raw.githubusercontent.com/Boddlnagg/midir/master/README.md)
- Virtual ports are supported by midir except on Windows (README: "virtual ports (except on Windows)"). — [midir README](https://raw.githubusercontent.com/Boddlnagg/midir/master/README.md)
- API: `MidiInput::connect(port, name, callback FnMut(u64 µs timestamp, &[u8], &mut T), data)` runs the callback on a backend thread. `MidiInput` is `Send` but not `Sync`. `MidiInput::ignore(Ignore)` sets message-type filtering, and by default nothing is ignored. — [docs.rs midir 0.11.2 MidiInput](https://docs.rs/midir/latest/midir/struct.MidiInput.html)
- `midly` latest is 0.5.3, last updated 2023-01-01 (stale but stable). `tauri-plugin-midi` latest is 0.3.1. — [crates.io midly](https://crates.io/api/v1/crates/midly); [crates.io tauri-plugin-midi](https://crates.io/api/v1/crates/tauri-plugin-midi)

### Inferences
- Default to WinMM for max compatibility. Consider `winmidi2` as an opt-in feature later. It would add DLL shipping, a 25H2 requirement and 64-bit only. For a 2026 Windows 11 target this may be acceptable but adds packaging work.
- Practical SysEx approach (design recommendation, not from a source): treat the device as request/response with timeouts and retry. Reassemble SysEx on input by buffering on F0 until F7. Send large dumps in chunks with pacing. Use a single owner thread for the MIDI connections, with channels to the Tauri commands. Keep `Ignore::None` so SysEx is not dropped.

### Gaps
- Exact SysEx buffer sizes per backend (WinMM `MIDIHDR` buffers, ALSA event size, the Windows MIDI Services path) were not verified, and midir internals were not read. No reliable source found on timeouts. Check the midir source (`src/backend/`) and test against the emulator.
- `wmidi`, `midi-msg`, and a generic Rust SysEx codec survey were not done. PipeWire: midir has no PipeWire-specific backend. Under PipeWire, ALSA seq works through `pipewire-alsa`/`a2jmidi` bridging, which I did not verify. The `jack` feature exists.
- I did not confirm the exact `midir` license (assumed MIT; verify on crates.io).

## 3. Frontend framework for a skeuomorphic knob/slider panel

### Takeaway
No sources were gathered in this session for this question. A recommendation here would rest on training knowledge only, so treat the following as unverified.

### Cited Findings
- Tauri v2 has first-class Vite and SvelteKit frontend configuration pages (also Leptos, Next.js, Nuxt, Qwik, Trunk). — [Tauri docs navigation](https://v2.tauri.app/start/prerequisites/) (sidebar "Frontend Configuration" list)
- Tauri's WebDriver docs offer a renderer-only browser mode that runs the frontend in plain Chrome against a Vite dev server, mocking `invoke()`. — [Tauri WebDriver docs](https://v2.tauri.app/develop/tests/webdriver/)

### Inferences
- (Unverified, from general knowledge) SVG for knobs and sliders with Pointer Events and `requestAnimationFrame` batching is typically enough for ~150 controls. Svelte 5 or Solid are lightweight choices. Keep parameter state in one store, coalesce drag updates to ~60 Hz, and rate-limit SysEx sends to the device separately. Use ARIA `role="slider"` with keyboard arrow-key support for accessibility.
- The WebDriver browser mode would let the UI be tested without the Rust backend.

### Gaps
- No verified information on knob component libraries (e.g. webaudio-controls, Svelte/React knob libraries), their maintenance status, or perf benchmarks. Needs a follow-up search.
- WebKitGTK rendering quirks (compositing, black webview on Wayland) exist: the Tauri Flatpak guide mentions `WEBKIT_DISABLE_COMPOSITING_MODE=1` as an optional fix. Perf of SVG animation on WebKitGTK was not measured. See [Tauri Linux graphics issues](https://v2.tauri.app/develop/debug/linux-graphics).

## 4. Sharing core code with a later plugin; licensing; SysEx from a plugin

### Takeaway
Put the SysEx codec, parameter map and patch model in a pure-Rust `no_std`-friendly core crate. Reuse it from Tauri (and any plugin) as a normal Rust dependency. VST3 SDK 3.8 is MIT, so a JUCE/C++ route no longer needs the Steinberg proprietary agreement. nih-plug is in maintenance mode, and VST3 builds with its default bindings are GPLv3-constrained. SysEx from a VST3 plugin is awkward and poorly supported by hosts. CLAP has a native SysEx event.

### Cited Findings
- VST3 SDK 3.8.0 (released 2025-10-20) is open source under the MIT license. — [VST 3 Developer Portal, Version 3.8.0](https://steinbergmedia.github.io/vst3_dev_portal/pages/Versions/Version+3.8.0.html); [VST 3 License](https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/VST3+License.html); [Steinberg press](https://steinberg.net/press/2025/vst-3-8)
- nih-plug: the framework is in maintenance mode, with a community fork at codeberg.org/BillyDM/nih-plug. The last commit I saw on the main repo was 2026-09-03. — [nih-plug README](https://raw.githubusercontent.com/robbert-vdh/nih-plug/master/README.md); [GitHub commits API](https://api.github.com/repos/robbert-vdh/nih-plug/commits?per_page=1)
- nih-plug is not published on crates.io under `nih_plug` (the API returned "does not exist"). Use a git dependency. — [crates.io API nih_plug](https://crates.io/api/v1/crates/nih_plug)
- nih-plug licensing: framework, libraries and examples are ISC. The VST3 bindings (vst3-sys) are GPLv3, so VST3 plugins built with them must comply with GPLv3 unless the bindings are replaced. — [nih-plug README, Licensing](https://raw.githubusercontent.com/robbert-vdh/nih-plug/master/README.md)
- nih-plug exports VST3 and CLAP, supports SysEx through user-defined message types, ships a `sysex` example, and has egui/iced/VIZIA GUI adapters. — [nih-plug README](https://raw.githubusercontent.com/robbert-vdh/nih-plug/master/README.md)
- JUCE latest release is 9.0.7 (2026-12-07). JUCE is dual-licensed AGPLv3 / commercial JUCE licence. The JUCE 8 tiers are Starter (revenue/funding up to $20,000, free), Indie (up to $300,000) and Pro. These come from a forum announcement and an aggregator blog, so check pricing on juce.com. — [JUCE LICENSE.md](https://github.com/juce-framework/JUCE/blob/master/LICENSE.md); [JUCE 8 announcement](https://forum.juce.com/t/juce-8-is-available-now/61809); [sonore.dev comparison (third party)](https://sonore.dev/blog/audio-plugin-frameworks-compared); [GitHub releases JUCE](https://api.github.com/repos/juce-framework/JUCE/releases/latest). The JUCE 9 licence terms were not checked.
- VST3 has no dedicated SysEx event. It uses `DataEvent` with type `kMidiSysEx`. JUCE's VST3 wrapper converts SysEx into `kDataEvent`. A JUCE forum thread discusses whether the F0/F7 framing bytes belong in the payload, and a later JUCE commit changed header/footer handling. — [JUCE forum: VST3 SysEx output](https://forum.juce.com/t/some-info-re-sending-out-midi-system-exclusive-messages-from-a-vst3/38662); [JUCE forum: VST3 SysEx bug](https://forum.juce.com/t/juce-vst3-sysex-midi-bug/58893); [JUCE commit 123576b](https://github.com/juce-framework/JUCE/commit/123576bb2c9d089949e3392338f8c36c764567fb)
- Steinberg forum user comment: SysEx input to a VSTi in Cubase "no longer seems to be taken" and "I've yet to see a VST3 plugin that relies on SYSEX". This is a single user opinion, not an official statement. — [Steinberg forums](https://forums.steinberg.net/t/sending-sysex-to-a-vsti-how/945419)
- CLAP has `CLAP_EVENT_MIDI_SYSEX` (`clap_event_midi_sysex`). The buffer lifetime from host to plugin is only the `process` call in which it is delivered (for the plugin-to-host direction see the header). — [clap events.h](https://github.com/free-audio/clap/blob/main/include/clap/events.h)
- clap-wrapper maps `CLAP_EVENT_MIDI_SYSEX` to a VST3 `DataEvent` with `kMidiSysEx`. — [clap-wrapper releases](https://github.com/free-audio/clap-wrapper/releases)
- Blue Cat's Plug'n Script exposes SysEx as a series of 4-byte events, showing hosts and plugins treat SysEx differently. — [Blue Cat Audio](https://www.bluecataudio.com/Blog/tip-of-the-day/how-to-handle-sysex-in-plugn-script/)

### Inferences
- A plugin that edits hardware should probably not rely on sending SysEx through the DAW's MIDI output at all. The usual alternative is for the plugin to open the hardware MIDI port itself (via midir inside the plugin, with care around realtime threads), or to use a companion app. This is an architecture risk to decide early.
- Rust core crate plus Tauri app plus an nih-plug/CLAP plugin share code at no cost. Licensing options: (a) CLAP-only via nih-plug (ISC, no GPL bindings involved); (b) VST3 via a Rust binding that is not GPLv3 (the MIT VST3 SDK enables new bindings, e.g. a fresh binding crate; not verified here); (c) JUCE (AGPLv3 or commercial) with the Rust core linked as a static library via FFI.
- Because nih-plug is in maintenance mode, the fork or another framework may be preferable for a new project.

### Gaps
- The VST3 SDK dual MIT/GPLv3 statement in the task brief was not confirmed. The sources I found say MIT only from 3.8. I did not check the VST3 spec for per-event SysEx size limits (the `DataEvent` size field is a `uint32`, but host behaviour varies). No official doc on how hosts handle plugin-originated SysEx was found.
- I did not check the community nih-plug fork's state, other Rust VST3 binding crates, or a full comparison against clack (a Rust CLAP wrapper that appeared in the search results).

## 5. Packaging and distribution (Windows, Linux, CI)

### Takeaway
Tauri bundles MSI and NSIS on Windows and deb/rpm/AppImage on Linux. Unsigned Windows builds work but trigger SmartScreen warnings, and Smart App Control on Windows 11 can block unsigned apps entirely. Flatpak is documented by Tauri via repackaging the `.deb`. MIDI access under Flatpak needs device permissions.

### Cited Findings
- Windows signing is not required to run, but SmartScreen warns on download. Windows 11 with Smart App Control on blocks unknown unsigned apps, and users can only turn Smart App Control off entirely. Since 2024 EV certificates no longer give instant SmartScreen reputation. EV and OV build reputation the same way. — [Tauri Windows signing](https://v2.tauri.app/distribute/sign/windows/)
- Tauri supports signing via `certificateThumbprint`, a custom `signCommand` (for Azure Key Vault with relic, or for cross-compiling), and Azure Artifact Signing (formerly Trusted Signing) via `artifact-signing-cli`. The docs' GitHub Actions example uses `tauri-apps/tauri-action`. — [Tauri Windows signing](https://v2.tauri.app/distribute/sign/windows/)
- The Tauri Flatpak guide builds a `.deb` first, then repackages it. It uses the GNOME runtime 51 and `finish-args`: `--socket=wayland`, `--socket=fallback-x11`, `--device=dri`, `--share=ipc`. It does not include any MIDI/ALSA permission. — [Tauri Flathub docs](https://v2.tauri.app/distribute/flatpak/)
- Flatpak docs: `--socket=pulseaudio` gives access to sound input, output, "MIDI and ALSA sound devices in `/dev/snd`"; `--device=all` is a broader fallback that also exposes webcams, CD/DVD drives and so on. — [Flatpak sandbox permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html); [flatpak-docs source](https://raw.githubusercontent.com/flatpak/flatpak-docs/master/docs/sandbox-permissions.rst)
- A Chromium bug report shows ALSA sequencer enumeration failing inside a Flatpak even though Flathub permissions already include `devices=all`, `sockets=pulseaudio` and `/dev/snd`. `cat /proc/asound/seq/clients` showed the device. This is evidence that ALSA seq inside a Flatpak can be unreliable (that issue is about Chromium, not midir). — [Chromium issue 533891244](https://issues.chromium.org/issues/533891244)
- Tauri also documents AppImage, Debian, RPM, AUR, Snapcraft and Microsoft Store distribution. — [Tauri docs navigation](https://v2.tauri.app/distribute/flatpak/)

### Inferences
- A Flatpak manifest for this app needs at least `--device=all` to open `/dev/snd/seq` (unverified for midir specifically; test on a real Flatpak). Flathub reviewers may question `--device=all`; the alternative `--socket=pulseaudio` is documented to include MIDI access. Test both.
- AppImage runs unsandboxed, so ALSA seq access depends only on the user's `audio` group and device permissions. No source was found for AppImage MIDI issues. The AppImage bundles WebKitGTK ABI-sensitive libs; test on the oldest supported distro.
- CI: a `windows-latest` + `ubuntu-latest` matrix with `tauri-apps/tauri-action` and secret-based signing is the documented path. Ubuntu runners need the `libwebkit2gtk-4.1-dev` set from section 1.

### Gaps
- NSIS vs MSI trade-offs, WebView2 bootstrapper options, auto-update (Tauri updater) and Linux package signing were not read in detail. The Tauri "Windows Installer" and "AppImage" pages were not fetched. No GitHub Actions workflow was verified end to end. Windows code signing costs were not researched.

## 6. Testing without hardware

### Takeaway
Plan on three layers: Rust unit tests on the pure codec with recorded SysEx fixtures, an in-process software emulator of the SH-201's SysEx behaviour (a trait-based MIDI I/O mock), and optionally virtual MIDI ports for end-to-end runs. Tauri's recommended end-to-end route is WebdriverIO.

### Cited Findings
- Tauri's WebDriver docs: the recommended route is WebdriverIO with `@wdio/tauri-service`. It supports IPC mocking, and the embedded WebDriver server needs no external driver. `tauri-driver` can drive the native WebDriver on Windows and Linux. A browser mode runs the frontend in plain Chrome with mocked `invoke()`. — [Tauri WebDriver](https://v2.tauri.app/develop/tests/webdriver/)
- The `tauri-driver` repo tag `tauri-driver-v3.0.0-alpha.2` was released on 2026-12-13, i.e. `tauri-driver` is mid-rewrite and in alpha. — [GitHub releases tauri](https://api.github.com/repos/tauri-apps/tauri/releases/latest)
- The Tauri docs also have a "Mock Tauri APIs" page for frontend unit tests. — [Tauri docs navigation](https://v2.tauri.app/develop/tests/webdriver/)
- midir supports virtual ports on Unix (`VirtualInput::create_virtual`) but not on Windows, so on Windows virtual ports must come from a third-party driver. — [docs.rs midir](https://docs.rs/midir/latest/midir/struct.MidiInput.html); [midir README](https://raw.githubusercontent.com/Boddlnagg/midir/master/README.md)

### Inferences
- Put all MIDI I/O behind a trait (`send(&[u8])`, `recv_stream`). Provide a `MockDevice` implementation backed by an emulator. This gives fast deterministic tests on both OSes with no virtual driver.
- For realistic port-level tests, loopMIDI on Windows and `snd-virmidi` / ALSA virtual ports on Linux are standard choices from general knowledge (not verified in this session).
- Vitest for frontend unit tests is a natural fit with Vite (general knowledge).

### Gaps
- Not verified: loopMIDI licence and CI usability, `snd-virmidi` setup on GitHub runners (needs kernel modules, likely not available on hosted runners), existing MIDI testing crates, and the SH-201's actual SysEx protocol (out of scope for this note; covered by another researcher).
- Playwright is not an option for Tauri's native webview according to the Tauri docs' recommended path, but I did not find an explicit statement on this.

## 7. Local patch library storage and file formats

### Takeaway
No sources were gathered on this question in this session. Only a pointer from the Tauri docs is cited.

### Cited Findings
- Tauri provides official plugins for SQL, Store and File System. — [Tauri docs navigation](https://v2.tauri.app/distribute/flatpak/) (Plugins list: SQL, Store, File System, Stronghold)

### Inferences
- (Unverified, design suggestion) Use `.syx` as the interchange format for single patches and dumps (bit-exact with the hardware). Use a JSON patch file (versioned schema, patch name, tags, the decoded parameters, optionally the raw SysEx as base64) as the native library format. Standard MIDI Files add little for patch storage. A plain folder of JSON files is simplest, diff-friendly and backup-friendly. SQLite is worth adding only if the library needs fast search over thousands of patches. It can be added later as an index over the files.

### Gaps
- No evidence gathered on library tools or formats used by comparable editors. SH-201's own file format (if any) is unknown here.

## Summary of verified versions (2026-12-13)

| Item | Version | Source |
|---|---|---|
| tauri (crate) | 2.13.1 | [crates.io](https://crates.io/api/v1/crates/tauri) |
| tauri-action | action-v1.0.0 (2026-06-29) | [GitHub](https://api.github.com/repos/tauri-apps/tauri-action/releases/latest) |
| midir | 0.11.2 (2026-11-25) | [crates.io](https://crates.io/api/v1/crates/midir) |
| midly | 0.5.3 (2023-01-01) | [crates.io](https://crates.io/api/v1/crates/midly) |
| tauri-plugin-midi | 0.3.1 (2026-10-21) | [crates.io](https://crates.io/api/v1/crates/tauri-plugin-midi) |
| JUCE | 9.0.7 (2026-12-07) | [GitHub](https://api.github.com/repos/juce-framework/JUCE/releases/latest) |
| VST3 SDK | 3.8.0 (2025-10-20), MIT | [VST3 portal](https://steinbergmedia.github.io/vst3_dev_portal/pages/Versions/Version+3.8.0.html) |
| WebKitGTK | 2.54 series (2026-09-16) | [webkitgtk.org](https://webkitgtk.org/2026/09/16/webkitgtk-2.54-highlights.html) |
| nih-plug | git only; last commit seen 2026-09-03; maintenance mode | [README](https://raw.githubusercontent.com/robbert-vdh/nih-plug/master/README.md) |
