# Existing projects and prior art for the Roland SH-201 (editors, librarians, frameworks)

Research date: 2026-12-13. About 14 tool calls. The web-search tool returns AI-written summaries, so claims that rest only on a summary are flagged. GitHub repo pages were fetched directly.

## 1. Open-source / freeware SH-201 editors and librarians

### Takeaway
I found one third-party SH-201 tool: a tiny Python backup/restore script (SH201Librarian). I found no open-source or freeware SH-201 editor, no Ctrlr, TouchOSC, Lemur, Max/PD or Web MIDI panel, and no DAW template. The only full editor is Roland's own, and Roland lists it as unsupported on modern Windows. The field is essentially open.

### Cited Findings
- **r-b-g-b/SH201Librarian**
  - What it is: a Python script that backs up all user patches from the synth to `.syx` files and restores a `.syx` file to a program slot, addressed as 0-31 or as A4, D2 and so on. It depends on `mido`. The README calls it "extremely basic backup". — [GitHub](https://github.com/r-b-g-b/SH201Librarian)
  - Activity: 9 commits, 1 star, 1 fork, 2 watchers. The page shows no license file and no recent-activity date, so I treat it as unlicensed (all rights reserved by default) and of unknown last update. — [GitHub](https://github.com/r-b-g-b/SH201Librarian)
  - Platforms: no OS is stated. Python plus mido is cross-platform in principle, but I did not verify it on either OS. It has no GUI and is not a parameter editor.
  - Use as reference: it should show the SH-201 patch-dump and write SysEx framing. I did not read `librarian.py`, so that is unverified. Reading it is worth doing.
- **No other third-party SH-201 tool found.**
  - Searches for a GitHub editor, "SH-201 sysex editor librarian", and Ctrlr, MIDI-OX, MIDI Quest or TouchOSC panels returned nothing SH-201-specific. — search summaries, e.g. [Sweetwater](https://www.sweetwater.com/insync/?p=212900) (no third-party tools mentioned)
  - A KVR/Image-Line forum thread exists about using the SH-201 with a DAW (2016, troubleshooting only). — [Image-Line forum](https://forum.image-line.com/viewtopic.php?p=1084252)
- **Official Roland editor**
  - Roland ships an SH-201 Editor (stand-alone and plug-in) and a Librarian. A later release added Audio Units support. — [Roland support](https://www.roland.com/us/support/by_product/sh-201), [Sweetwater](https://www.sweetwater.com/insync/?p=212900)
  - The editor reaches effects, system and other parameters the front panel does not expose. — [Sound On Sound review](https://www.soundonsound.com/node/4911348) (as summarized by the search tool)
  - Roland's JP site lists "SH-201 Editor/Librarian for Windows (Ver.1.10)" as the newest Windows release. — [Roland JP](https://www.roland.com/jp/support/by_product/sh-201/updates_drivers/489b7362-6d21-4cce-a37e-3eaea10d1daa/)

### Inferences
- A new editor would be the first open, cross-platform SH-201 editor. Nothing found needs to be forked or reused for the editor UI.
- Do not assume SH201Librarian can be copied. Without a license file it is legally ambiguous. Use it only to cross-check behaviour, or ask the author.

### Gaps
- I did not search Gearspace, Muffwiggler, Reddit, VI-Control or Archive.org, so older forum-only tools (for example a MIDI-OX sysex template) could exist. The tool's search results did not index them.
- I did not read `librarian.py`, so its protocol details (checksums, dump request sequence) are unreported.
- I did not search GitLab, SourceForge or Codeberg specifically for SH-201.

## 2. Does any project document the SysEx parameter map in a data file?

### Takeaway
No machine-readable SH-201 parameter map (JSON, YAML or XML) was found. The only authoritative source is Roland's MIDI Implementation PDF, which has a Parameter Address Map. A machine-readable map would have to be built from that PDF.

### Cited Findings
- **Roland MIDI Implementation** (v1.00, dated 2006-03-01 per ManualsLib) contains the Parameter Address Map on page 4, plus the System Exclusive and Realtime sections. — [ManualsLib](https://www.manualslib.com/manual/314743/Roland-Sh-201.html?page=4). Roland's download page: [Roland SH-201 manuals](https://www.roland.com/global/support/by_product/sh-201/owners_manuals/)
- **SysEx framing** (summarized from ManualsLib):
  - Model ID is `00 00 16`.
  - An RQ1 example is `F0 41 10 00 00 16 11 20 02 03 00 00 00 00 05 56 F7`, which requests a patch delay parameter. Some addresses are split into nibble-style bytes (for example ABH sent as 0AH 0BH). Temporary patch start address is shown as `10 00 15 42H`.
  - Source: [ManualsLib p.4](https://www.manualslib.com/manual/314743/Roland-Sh-201.html?page=4) via the search summary. I could not read the table itself, so treat these byte values as unconfirmed until checked against the PDF.
  - Device ID range is conflicting between sources: `00H-17H, 7FH` versus `10H-17H, 7FH`. This is unresolved.
- **Control-change list and parameter list** are in the owner's manual: [CC list](https://www.manualsdir.com/manuals/195058/roland-sh-201.html?page=72), [parameter list](https://www.manualslib.com/manual/141795/Roland-Sh-201.html?page=68).
- A full-text copy of the manual is on [Archive.org](https://archive.org/download/manualsonline-id-f2cb3224-a46a-4843-8d06-3b81937b97d3/f2cb3224-a46a-4843-8d06-3b81937b97d3.pdf).
- **Reference of Roland's own conventions:** the KnobKraft table shows many Roland devices with working SysEx adaptations (see section 5). The SE-02 adaptation reportedly imports USB-backup PRM files via a "MammaScan converter mapping". — [KnobKraft README](https://github.com/christofmuc/KnobKraft-orm)

### Inferences
- The parameter map must be transcribed from the PDF into a definition file. That is feasible, since Roland maps are regular tables of address, size and range.
- The editor/librarian file formats (section 3) are probably the best way to verify the map empirically, by comparing the editor's output to the SysEx on the wire.

### Gaps
- The actual address table contents were not retrieved. A follow-up should download the Roland PDF and extract the table.
- The device ID range conflict is not resolved.

## 3. Patch libraries and the official editor's file formats

### Takeaway
The official editor saves single patches as `.she` and Librarian collections as `.shl`. Both are Roland-proprietary and I found no public spec for either. The Librarian backs up 32 USER patches. Several commercial or free patch sets exist in these formats, so a new editor that imports `.she` and `.shl` would unlock existing libraries.

### Cited Findings
- A third-party soundset states: single patches are `.she` (the SH-201 Editor format) and libraries are `.shl` (SH-201 Librarian format). — [KVR: RCS Sound Soundset Vol. 3](https://www.kvraudio.com/product/soundset-vol-3-for-roland-sh-201-by-rcssound)
- Roland's own Librarian procedure: connect via USB, select the SH-201 as MIDI input and output, click READ in the Main window; 32 USER patches are backed up; WRITE after loading a file restores them. — [SH-201 manual p.56](https://www.manualsdir.com/manuals/195058/roland-sh-201.html?page=56)
- Roland's editor download includes custom patches by Jean-Michel Jarre, Jordan Rudess and Richard Barbieri. — [Roland support](https://www.roland.com/us/support/by_product/sh-201); also [MusicRadar: Free SH-201 patches from Roland](https://www.musicradar.com/news/tech/free-sh-201-patches-from-roland-140583)
- The `.syx` route also works: SH201Librarian reads and writes plain `.syx` dumps per patch. — [GitHub](https://github.com/r-b-g-b/SH201Librarian)
- Other soundsets exist on KVR, for example the RCS Sound series (vol. 3 is trance). — [KVR](https://www.kvraudio.com/product/soundset-vol-3-for-roland-sh-201-by-rcssound)

### Inferences
- `.she` and `.shl` are likely thin wrappers around the SysEx patch data, possibly with headers. This is not confirmed. Comparing a saved `.she` against a captured SysEx dump of the same patch would show it quickly.
- Supporting `.syx` import and export plus `.she` and `.shl` import would make a new tool compatible with the existing libraries.

### Gaps
- No documentation of `.she` or `.shl` internals was found.
- Library sizes and download locations for patch banks were not enumerated. This needs a pass over KVR, Gearspace, Archive.org and Roland Clan.
- I did not find (and did not look for) `.mid`-format patch banks.

## 4. Known complaints about the official editor

### Takeaway
The main documented problem is platform support. Roland lists the editor as out of support or non-working on Windows 8 and 8.1 64-bit, and the driver needs workarounds on Windows 10. I found no detailed feature-level complaints, so the list of feature gaps is thin.

### Cited Findings
- Roland's Windows 8 64-bit compatibility notice lists the SH-201 driver as compatible but the Editor/Librarian as "out of support" and the plug-in editor as "Cannot work". — [Roland support news 12102601](https://proav.roland.com/de/support/support_news/12102601) (via search summary)
- Roland's Windows 8.1 64-bit page lists the SH-201 as "No" for both hardware/driver and exclusive software. — [Roland support news 15011901](https://proav.roland.com/es/support/support_news/15011901) (via search summary)
- A Roland Clan thread describes the Windows 8 driver failing on Windows 10 64-bit. Workarounds were a community-shared driver, disabling Secure Boot, and bcdedit driver-signing changes. One user says the driver gets disabled after each major Windows 10 update. Another reported distorted USB audio input with no confirmed fix. — [Roland Clan](https://www.forums.rolandclan.com/viewtopic.php?p=291028) (via search summary; not opened directly)
- Roland's 2018 to 2020 Windows 10 update notices exist but I could not confirm that they mention the SH-201. — [Roland 180501](https://www.roland.com/us/support/support_news/180501/)
- The editor is a stand-alone plus plug-in pair. The plug-in is VST and AU, so it requires a plug-in host. A 32-bit-era plug-in on 64-bit hosts is a plausible problem but I found no direct report. — [Roland India](https://in.roland.com/products/sh-201) (VSTi mentioned)

### Inferences
- Likely demand: a 64-bit, modern-OS editor that works without the Roland USB driver or at least does not depend on the old plug-in format. This is inferred from the compatibility notices.
- Feature complaints (for example missing patch search, no tagging, no randomize, no undo) are not documented in anything I found.

### Gaps
- No Gearspace, Muffwiggler, Reddit or VI-Control complaint threads were found or searched in depth. A direct forum search is still needed.
- No information on whether the editor works under Wine on Linux.
- The Roland Clan thread and Roland compatibility pages were seen only via search summaries. They should be opened to verify the wording.

## 5. Related Roland editors with open protocol implementations

### Takeaway
KnobKraft Orm has Roland adaptations (Juno-DS, JD-Xi, D-50, JV and XV series, SE-02 and others), and Edisyn has Roland D-110 and JV-80/880 editors. Gaia Tool is an Apache-2.0 Java editor for the Roland GAIA SH-01. The Gaia tool is the closest architectural analogue found. All three can serve as references for Roland SysEx handling (DT1/RQ1, checksum).

### Cited Findings
- **Gaia Tool (Laurens Holst / grauw)**
  - Java editor for viewing and editing GAIA SH-01 settings on PC or Mac, with arpeggio editing and a patch library. License Apache-2.0. Source is on Mercurial (sr.ht), not GitHub. Original dates to 2010. — [Gaia Tool](https://grauw.nl/projects/gaia-tool/)
  - A GitHub fork by rarecoil, also Apache-2.0 and Java, last pushed Nov 2023, 0 stars. — [awesome.ecosyste.ms](https://awesome.ecosyste.ms/projects/github.com%2Frarecoil%2Fgaia-tool)
  - Linux/Windows: Java, so the platforms should be fine, but I did not confirm it from the project page.
- **Roland GAIA Synthesizer Sound Designer**: official, closed-source Windows/Mac. — [Roland](https://www.roland.com/us/products/gaia_synthesizer_sound_designer/)
- **Momo GAIA SH-01 Sound Editor**: commercial VST/AU/standalone, 5.90 EUR. — [Synthtopia](https://www.synthtopia.com/content/2019/11/07/roland-gaia-sh-01-sound-editor-controller/)
- **KnobKraft Orm adaptations for Roland** (from the live README table): JX-8P (alpha), Juno-DS (works, contributed by @mslinn), D-50 (works), JD-Xi (alpha, "100% AI generated"), JV-80/880/90/1000 (beta), JV-1080/2080 (beta), MKS-50 (alpha), MKS-70 (beta), MKS-80 (works, native), SE-02 (beta), U-20/U-220 (alpha), V-Drums TD-07 (alpha), XV-3080/5080/5050 (works). SH-201, Gaia SH-01 and System-1 are not on the list. — [KnobKraft README](https://github.com/christofmuc/KnobKraft-orm)
  - The adaptations live in the repo's `adaptations` folder and are Python. License of the app is AGPL-3.0. — [KnobKraft repo](https://github.com/christofmuc/KnobKraft-orm)
- **Edisyn Roland support:** D-110 (Tone, Multi) and JV-80/JV-880 (Single, Multi). No SH-201, SH-01, Juno-DS or JD-Xi. — [Edisyn README](https://github.com/jungle-bits/edisyn)
- **JSynthLib** lists some Roland models (D-10, JV80, MT32, TD6). The list is undated and the project looks old. — [JSynthLib wiki](https://sourceforge.net/p/jsynthlib/wiki/Supported%20Synths)
- **Ctrlr panels for Roland on SourceForge:** CtrlrX-based editors exist for the JD-990, C-M3R and C-PLG150-AN (a "Version 2.0 (2/22/2026)" listing). — [JD-990](https://www.sourceforge.net/projects/jd990-super-editor), [C-M3R](https://sourceforge.net/projects/c-m3r-editor/files), [PLG150-AN](https://sourceforge.net/projects/c-plg150-an) (search listings only; licenses unchecked)
- Roland's MIDI Implementation EULA prohibits reverse engineering of Roland software. This applies to Roland's editor binaries, not to the published MIDI documents. — noted in the search summary for [Gaia Tool](https://grauw.nl/projects/gaia-tool/); treat as unverified and check the actual EULA.

### Inferences
- Because the SH-201 uses the Roland SysEx scheme (header `F0 41 dev 00 00 16`, RQ1 `11`, DT1 `12`, checksum), any Roland-aware code in KnobKraft or the Gaia Tool is a useful pattern. Whether the SH-201 uses exactly the same framing as the newer synths is not confirmed.
- Licensing matters for reuse. AGPL-3.0 (KnobKraft) is strongly copyleft: code copied into a closed or differently licensed editor is problematic. Apache-2.0 (Gaia Tool, Edisyn) is permissive. Reading code for ideas is fine either way.

### Gaps
- I did not check licenses of the SourceForge Ctrlr panels or the Edisyn fork's upstream license (the fork page shows Apache-2.0; upstream eclab/edisyn was not checked).
- I did not check for open-source editors for JD-Xi, Juno-DS or System-1 beyond KnobKraft adaptations.
- Last-updated dates for most projects were not retrievable from the fetched pages. The KnobKraft release listed is 2.10.2.

## 6. Generic definition-driven editor frameworks (Windows + Linux)

### Takeaway
Three candidates exist. Ctrlr/CtrlrX is the most flexible for building a custom panel, but it is a plugin-style panel tool and the license picture is mixed. KnobKraft Orm is a librarian with Python adaptations, which is a good fit for patch management. Edisyn is Java, pure code, and requires writing a Java class per synth. All three run on Windows and Linux.

### Cited Findings
- **KnobKraft Orm**
  - License AGPL-3.0. Cross-platform JUCE app. Python "adaptations" define a synth. Recent repo: 2,907 commits, 298 stars, 97 open issues. Listed Linux install via Nix. Docs: [knobkraft.com/docs](https://knobkraft.com/docs/). — [GitHub](https://github.com/christofmuc/KnobKraft-orm)
  - It is a librarian rather than a parameter editor. The programming guide is at [knobkraft.com/docs/programming-guide](https://knobkraft.com/docs/programming-guide/). Whether it has any editing UI beyond library functions was not checked.
- **Ctrlr (Roman Kubiak) / CtrlrX (Damien Sellier fork)**
  - Windows, macOS and Linux. Panels are XML files, extended with Lua scripting, and can be hosted as VST/AU plugins. CtrlrX adds VST3, AU and AAX. — [CtrlrX README](https://github.com/damiensellier/CtrlrX)
  - License: engine dual-licensed BSD-3-Clause and GPL-2.0-or-later; the CtrlrX repo has autobuild scripts for Linux, macOS and Windows and 1,239 commits. — [CtrlrX](https://github.com/damiensellier/CtrlrX)
  - A reported statement by the original author that panels fall outside the GPL (forum quote, not formal text). — search summary, [CtrlrX](https://github.com/randrej/CtrlrX) listing. SourceForge lists Ctrlr v4 under LGPLv3: [Ctrlr v4](https://sourceforge.net/projects/ctrlrv4/). These conflict, so license varies by version.
- **Edisyn (Sean Luke)**
  - Pure Java, runs on macOS, Linux and Windows, Apache-2.0 (fork page). Many synth editors, no SH-201. Has randomize, merge, morph, hill-climbing and infinite undo. The manual describes how to write a new editor. Developer works mainly on macOS and asks for Windows and Linux feedback. Needs Java 11+ on Windows; there are high-DPI font issues on Windows 4K. — [Edisyn README](https://github.com/jungle-bits/edisyn)
  - Edisyn is code-defined rather than file-defined: a new synth means a new Java class. That is my reading of "how to make new patch editors" in the README, not something I checked in the manual.
- **JSynthLib**: Java, older SourceForge project, supports some Roland models; staleness likely but unverified. — [SourceForge wiki](https://sourceforge.net/p/jsynthlib/wiki/User%20Guide)
- **Renoise SysEx Librarian / macOS "SysEx Librarian"**: simple SysEx send/receive tools. — [Renoise](https://renoise.com/tools/sysex-librarian). Not checked for Windows/Linux.
- **Commercial or not-checked:** Midi-Quest, MIDI Editor Generic and Sound Diver (SOS review exists) were in the brief, but I did not research them. Sound Diver is historic. — [SOS review](https://www.soundonsound.com/reviews/emagic-sound-diver-3)

### Inferences
- If the goal is a custom-looking editor with a plugin form factor, CtrlrX gets the most done quickly. If the goal is a native, standalone, maintainable app, a custom build (for example Web MIDI, JUCE or Qt) with a JSON parameter map is cleaner.
- If the goal is only library management, writing a KnobKraft adaptation for the SH-201 is the cheapest route, and it brings the cost of AGPL to the adaptation file only if it is contributed upstream. That licensing point is unverified.

### Gaps
- I did not verify Midi-Quest, MIDI Editor Generic, Vital-style tools, Web MIDI-based tools (for example browser editors) or Max/PD.
- I did not confirm Linux status for Ctrlr (current builds), nor the maintenance level of Ctrlr proper (Kubiak's repo) versus CtrlrX.
- Edisyn's `docs` manual and license text were not opened.
