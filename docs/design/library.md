# The patch library

The design of the patch library (Tasks 24 and 25), with the owner's choices of 2026-12-17. The spec asks for "save, rename (12 characters), tag, import/export (`.syx`, own JSON), and send a patch to a user slot"; the plan adds listening through the temporary patch.

## The owner's choices (2026-12-17)

- **Where:** in the app data directory, as the plan said. The folder `Library` sits in `%APPDATA%\io.github.norwedish.sh201editor` on Windows and in `~/.local/share/io.github.norwedish.sh201editor` on Linux.
- **Files:** one JSON file per patch, so a damaged file costs one patch.
- **Adding patches:**
  - save the synth's current patch, read fresh from the synth with its changes;
  - import a `.syx` file: a backup of the 32 user patches, or a file with one patch;
  - import the library's own JSON;
  - read chosen user slots from the synth.
- **Duplicates:** a patch that is already in the library byte for byte is skipped, and the editor says how many were skipped.
- **Export:** one patch at a time, as `.syx` or as JSON. A `.syx` file addresses the temporary patch, so whoever sends it to the synth with any SysEx tool hears the sound without overwriting a user slot.
- **Listening:** the editor writes the patch to the synth's temporary patch. If the patch on the synth was changed since it was read, the editor asks first, because listening replaces those changes.
- **Deleting:** after a confirmation, the file moves to `Library/Deleted`, so a mistake can be undone by hand.
- **Where in the editor:** a LIBRARY button in the top bar, next to BACKUP, opens the library's window.
- **Tags:** free text. The tags in use are offered as suggestions and as filters.
- **Dependency:** `serde_json` becomes a direct dependency of the editor, for the JSON files. Tauri already brings it, so the build gains nothing new.

## The file format

```json
{
  "format": "SH-201 Editor patch",
  "version": 1,
  "tags": ["bass", "mono"],
  "source": "SH-201, USER A-1",
  "added": "2026-12-17T20:12:47Z",
  "data": "…"
}
```

- **`data`:** the patch's 1240 bytes as hexadecimal, its 22 blocks in address order. The name is part of the data, so renaming changes the data.
- **`source`:** where the patch came from, in words, such as "SH-201, USER A-1" or "SH-201 backup 2026-12-16 22-27-55.syx, USER A-1". An imported JSON file keeps its source and tags.
- **`added`:** when the patch entered this library, in UTC.
- **File names:** each file is named after the moment it was added, such as `18f2c3a1b2c.json`. The editor reads every `.json` file in the folder, so a file moved back from `Deleted` by hand counts again. A deleted file is named after its patch, such as `Test Bass 18f2c3a1b2c.json`, so it is easy to find.
- **Problems:** a file the editor cannot read is listed with the reason, never skipped in silence. Data bytes above 7F are refused, because they cannot be sent as SysEx.

## Talking to the synth

- **Listening:** the 22 DT1 messages of the patch go to the temporary patch at the restore's pace (40 ms apart). The editor then reads the temporary patch back, which also updates the panel. The SH-201 takes Common, the tones, Delay, Reverb and Arpeggio Common written as whole blocks to its temporary patch, and plays them (the randomizer, on 2026-12-21), and the arpeggio pattern blocks too (the pattern editor, on 2026-12-29). Listening itself was not tried on the hardware.
- **Changed since read:** a change made in the editor (a parameter or the name), or one the synth reports, marks the patch as changed. Changes on the synth that it does not report stay unseen. Reading the patch clears the mark: on connecting, after another patch is chosen, and after listening. So do WRITE and saving the patch to the library. The question before listening offers to save the changes to the library first.
- **Saving the current patch:** the editor reads the temporary patch fresh, so the library gets what the synth plays, including changes the synth did not report.
  - Its source names the slot the synth chose, such as "SH-201, USER A-1", with ", edited" if it changed since.
  - After a library patch was played through the temporary patch, the synth still shows its slot, so the source is "SH-201, temporary patch".
- **Reading user slots:** one RQ1 per chosen slot, as a backup does.
- **Sending to a user slot:** after a confirmation that names the slot and the patch in it now, the editor writes the patch and reads it back, as a restore of one slot does.
- **Without a connection:** browsing, renaming, tagging, importing, exporting and deleting work. Listening, saving the current patch, reading user slots and sending to a slot need a connection.

## Sign-off

- [x] The owner chose the points above on 2026-12-17.
