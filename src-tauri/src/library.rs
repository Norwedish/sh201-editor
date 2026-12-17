//! The patch library on disk (Task 24): one JSON file per patch, in the
//! editor's app data folder. `docs/design/library.md` has the format and the
//! owner's choices.

use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sh201_core::map::PatchSlot;
use sh201_core::patch::{Patch, patches_from_syx};
use sh201_core::sysex::DeviceId;

/// What the `format` field of a library file says.
const FORMAT: &str = "SH-201 Editor patch";
/// The version of the file format that this editor reads and writes.
const VERSION: u32 = 1;
const EXTENSION: &str = "json";
/// Where deleted patches go, inside the library's folder.
pub const DELETED: &str = "Deleted";
/// How many names `create` tries before it gives up.
const MAX_ATTEMPTS: u32 = 10_000;

/// A patch in the library, as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The file name without `.json`.
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    /// Where the patch came from, in words.
    pub source: String,
    /// When the patch entered the library, in UTC.
    pub added: String,
}

/// A file that the library cannot read or import, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreadable {
    pub file: String,
    pub reason: String,
}

/// What the library holds: its patches by name, and the files in its folder
/// that it cannot read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub unreadable: Vec<Unreadable>,
}

/// A patch to add, and where it came from.
#[derive(Debug, Clone)]
pub struct NewPatch {
    pub patch: Patch,
    pub source: String,
    pub tags: Vec<String>,
}

/// What adding patches did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub added: Vec<Entry>,
    /// The names of the patches that were in the library already.
    pub skipped: Vec<String>,
}

/// What importing files did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub added: Vec<Entry>,
    /// The names of the patches that were in the library already.
    pub skipped: Vec<String>,
    /// The files that could not be imported.
    pub failed: Vec<Unreadable>,
}

/// A library file as it is on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    format: String,
    version: u32,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    added: String,
    /// The patch's 1240 bytes, as hexadecimal.
    data: String,
}

/// The library's folder, in the editor's app data folder.
pub fn folder(app_data: &Path) -> PathBuf {
    app_data.join("Library")
}

/// The library's patches by name, and the files it cannot read. A missing
/// folder holds none.
pub fn list(folder: &Path) -> Listing {
    let mut listing = Listing::default();
    for (id, path) in files(folder) {
        match read(&path) {
            Ok((stored, patch)) => listing.entries.push(entry(id, &stored, &patch)),
            Err(reason) => listing.unreadable.push(Unreadable {
                file: file_name(&path),
                reason,
            }),
        }
    }
    listing.entries.sort_by(|first, second| {
        (first.name.to_lowercase(), &first.id).cmp(&(second.name.to_lowercase(), &second.id))
    });
    listing
        .unreadable
        .sort_by(|first, second| first.file.cmp(&second.file));
    listing
}

/// The patch with `id`.
pub fn load(folder: &Path, id: &str) -> Result<Patch, String> {
    let path = path_of(folder, id)?;
    read(&path)
        .map(|(_, patch)| patch)
        .map_err(|reason| format!("{}: {reason}", file_name(&path)))
}

/// Adds patches, each as a new file, and skips those that are in the
/// library already, byte for byte. `now` is when they enter it.
pub fn add(folder: &Path, patches: Vec<NewPatch>, now: SystemTime) -> Result<Added, String> {
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let mut known: HashSet<Vec<u8>> = files(folder)
        .iter()
        .filter_map(|(_, path)| read(path).ok())
        .map(|(_, patch)| patch.bytes().to_vec())
        .collect();
    let added = utc(now);
    let stem = id_at(now);
    let mut outcome = Added::default();
    for new in patches {
        if !known.insert(new.patch.bytes().to_vec()) {
            outcome.skipped.push(new.patch.name());
            continue;
        }
        let stored = Stored {
            format: FORMAT.to_string(),
            version: VERSION,
            tags: clean_tags(&new.tags),
            source: new.source,
            added: added.clone(),
            data: hex(new.patch.bytes()),
        };
        let id = create(folder, &stem, &stored)?;
        outcome.added.push(entry(id, &stored, &new.patch));
    }
    Ok(outcome)
}

/// Renames a patch: printable ASCII, at most 12 characters, as the synth
/// takes them.
pub fn rename(folder: &Path, id: &str, name: &str) -> Result<Entry, String> {
    update(folder, id, |stored, patch| {
        patch.set_name(name).map_err(|error| error.to_string())?;
        stored.data = hex(patch.bytes());
        Ok(())
    })
}

/// Gives a patch these tags: trimmed, without empty ones, and each once
/// whatever its case.
pub fn set_tags(folder: &Path, id: &str, tags: &[String]) -> Result<Entry, String> {
    update(folder, id, |stored, _| {
        stored.tags = clean_tags(tags);
        Ok(())
    })
}

/// Moves a patch's file to the `Deleted` folder, named after the patch, so
/// that it is easy to find and to move back by hand.
pub fn delete(folder: &Path, id: &str) -> Result<(), String> {
    let path = path_of(folder, id)?;
    if !path.is_file() {
        return Err(format!("the library has no patch {id:?}"));
    }
    let deleted = folder.join(DELETED);
    std::fs::create_dir_all(&deleted).map_err(|error| format!("{}: {error}", deleted.display()))?;
    let prefix = read(&path)
        .ok()
        .map(|(_, patch)| safe_file_name(&patch.name()))
        .filter(|name| !name.is_empty());
    let stem = match prefix {
        Some(prefix) if !id.starts_with(&format!("{prefix} ")) => format!("{prefix} {id}"),
        _ => id.to_string(),
    };
    let target = free_path(&deleted, &stem);
    std::fs::rename(&path, &target).map_err(|error| format!("{}: {error}", target.display()))
}

/// Imports files: the patches of `.syx` files, and patches in the
/// library's own JSON. Each file is imported on its own, so one that fails
/// leaves the others.
pub fn import_files(folder: &Path, paths: &[PathBuf], now: SystemTime) -> Imported {
    let mut imported = Imported::default();
    for path in paths {
        match import(folder, path, now) {
            Ok(added) => {
                imported.added.extend(added.added);
                imported.skipped.extend(added.skipped);
            }
            Err(reason) => imported.failed.push(Unreadable {
                file: file_name(path),
                reason,
            }),
        }
    }
    imported
}

/// Imports one file: the patches of a `.syx` file, for any slot, or a patch
/// in the library's own JSON, which keeps its tags and source.
fn import(folder: &Path, path: &Path, now: SystemTime) -> Result<Added, String> {
    let file = file_name(path);
    let patches = match extension_of(path).as_deref() {
        Some("syx") => {
            let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
            let patches = patches_from_syx(&bytes).map_err(|error| error.to_string())?;
            if patches.is_empty() {
                return Err("the file holds no SH-201 patch".to_string());
            }
            patches
                .into_iter()
                .map(|(slot, patch)| NewPatch {
                    patch,
                    source: format!("{file}, {}", slot_words(slot)),
                    tags: Vec::new(),
                })
                .collect()
        }
        Some("json") => {
            let (stored, patch) = read(path)?;
            vec![NewPatch {
                patch,
                source: stored.source,
                tags: stored.tags,
            }]
        }
        _ => return Err("only .syx and .json files can be imported".to_string()),
    };
    add(folder, patches, now)
}

/// Writes a patch to `path`: as `.syx` for the temporary patch, or in the
/// library's own JSON. A file already there is replaced, as the save dialog
/// asks about that.
pub fn export(folder: &Path, id: &str, path: &Path) -> Result<(), String> {
    let source = path_of(folder, id)?;
    let (stored, patch) =
        read(&source).map_err(|reason| format!("{}: {reason}", file_name(&source)))?;
    let bytes = match extension_of(path).as_deref() {
        Some("syx") => patch.to_syx(PatchSlot::Temporary, DeviceId::DEFAULT),
        Some("json") => to_json(&stored)?.into_bytes(),
        _ => return Err(format!("{}: export as .syx or .json", file_name(path))),
    };
    std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// A moment in UTC, such as "2026-12-17T20:12:47Z".
pub fn utc(moment: SystemTime) -> String {
    let seconds = moment
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (year, month, day) = civil_from_days(seconds / 86_400);
    let time = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

/// The year, month and day `days` after 1970-01-01, by Howard Hinnant's
/// `civil_from_days`.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

/// The `.json` files directly in the folder, with their ids.
fn files(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let json = extension_of(&path).as_deref() == Some(EXTENSION);
            let id = path.file_stem()?.to_str()?.to_string();
            (json && path.is_file()).then_some((id, path))
        })
        .collect()
}

/// A library file and its patch, or why it cannot be read.
fn read(path: &Path) -> Result<(Stored, Patch), String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let stored: Stored =
        serde_json::from_str(&text).map_err(|error| format!("not a library file: {error}"))?;
    if stored.format != FORMAT {
        return Err(format!("not an {FORMAT}, but {:?}", stored.format));
    }
    if stored.version != VERSION {
        return Err(format!(
            "format version {}, where this editor reads version {VERSION}",
            stored.version
        ));
    }
    let bytes = unhex(&stored.data).ok_or("the patch data is not hexadecimal")?;
    let patch = Patch::from_bytes(&bytes).map_err(|error| error.to_string())?;
    Ok((stored, patch))
}

/// Changes a patch's file through `change`, then writes it back whole.
fn update(
    folder: &Path,
    id: &str,
    change: impl FnOnce(&mut Stored, &mut Patch) -> Result<(), String>,
) -> Result<Entry, String> {
    let path = path_of(folder, id)?;
    let (mut stored, mut patch) =
        read(&path).map_err(|reason| format!("{}: {reason}", file_name(&path)))?;
    change(&mut stored, &mut patch)?;
    replace(&path, &to_json(&stored)?)?;
    Ok(entry(id.to_string(), &stored, &patch))
}

/// Writes a new file named `stem`, or `stem-2` and so on when that name is
/// taken, and gives its id.
fn create(folder: &Path, stem: &str, stored: &Stored) -> Result<String, String> {
    let text = to_json(stored)?;
    for attempt in 1..=MAX_ATTEMPTS {
        let id = if attempt == 1 {
            stem.to_string()
        } else {
            format!("{stem}-{attempt}")
        };
        let path = folder.join(format!("{id}.{EXTENSION}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(text.as_bytes())
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                return Ok(id);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Err(format!(
        "{}: no free file name for a new patch",
        folder.display()
    ))
}

/// Writes `text` to `path` through a file beside it, so that a failed
/// write leaves the old file whole.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, text).map_err(|error| format!("{}: {error}", partial.display()))?;
    std::fs::rename(&partial, path).map_err(|error| format!("{}: {error}", path.display()))
}

/// `folder/stem.json`, or `folder/stem (2).json` and so on when that is
/// taken.
fn free_path(folder: &Path, stem: &str) -> PathBuf {
    let mut attempt = 1;
    loop {
        let name = if attempt == 1 {
            format!("{stem}.{EXTENSION}")
        } else {
            format!("{stem} ({attempt}).{EXTENSION}")
        };
        let path = folder.join(name);
        if !path.exists() {
            return path;
        }
        attempt += 1;
    }
}

/// The file of the patch with `id`. An id is a file name without `.json`,
/// so one that would lead out of the folder is refused.
fn path_of(folder: &Path, id: &str) -> Result<PathBuf, String> {
    let plain = !id.is_empty() && !id.contains(['/', '\\', ':', '\0']) && id != "." && id != "..";
    if plain {
        Ok(folder.join(format!("{id}.{EXTENSION}")))
    } else {
        Err(format!("{id:?} is not a patch of the library"))
    }
}

fn entry(id: String, stored: &Stored, patch: &Patch) -> Entry {
    Entry {
        id,
        name: patch.name(),
        tags: stored.tags.clone(),
        source: stored.source.clone(),
        added: stored.added.clone(),
    }
}

/// Tags trimmed, without empty ones, and each once whatever its case.
fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    tags.iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty() && seen.insert(tag.to_lowercase()))
        .map(str::to_string)
        .collect()
}

/// A patch name as part of a file name: characters that Windows or Linux
/// do not allow there become `_`.
fn safe_file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|character| {
            if character.is_control() || "<>:\"/\\|?*".contains(character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    safe.trim_end_matches(['.', ' ']).to_string()
}

/// How the synth names a slot, for a patch's source.
fn slot_words(slot: PatchSlot) -> String {
    match slot {
        PatchSlot::Temporary => "temporary patch".to_string(),
        PatchSlot::User(user) => format!("USER {}", user.label()),
    }
}

/// The file's id: the moment it was added, in milliseconds, as hexadecimal.
fn id_at(now: SystemTime) -> String {
    let millis = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    format!("{millis:x}")
}

fn to_json(stored: &Stored) -> Result<String, String> {
    serde_json::to_string_pretty(stored)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| {
            [
                DIGITS[usize::from(byte >> 4)],
                DIGITS[usize::from(byte & 0x0F)],
            ]
        })
        .map(char::from)
        .collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|start| u8::from_str_radix(text.get(start..start + 2)?, 16).ok())
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The file's extension in lower case.
fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use sh201_core::map::{PatchSlot, UserPatch};
    use sh201_core::patch::{Patch, user_patches_to_syx};
    use sh201_core::sysex::DeviceId;

    use super::*;

    /// A new, empty folder for one test.
    fn scratch(test: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("sh201-library-{test}-{}", std::process::id()));
        let _gone = std::fs::remove_dir_all(&folder);
        folder
    }

    /// 2026-12-17 20:12:47 UTC.
    fn now() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_797_538_367)
    }

    fn named(name: &str) -> Patch {
        let mut patch = Patch::new();
        patch.set_name(name).unwrap();
        patch
    }

    fn new_patch(name: &str, source: &str) -> NewPatch {
        NewPatch {
            patch: named(name),
            source: source.to_string(),
            tags: Vec::new(),
        }
    }

    /// Adds one patch and gives its id.
    fn add_one(folder: &Path, name: &str) -> String {
        add(folder, vec![new_patch(name, "")], now()).unwrap().added[0]
            .id
            .clone()
    }

    #[test]
    fn keeps_the_library_in_the_app_data_folder() {
        assert_eq!(
            folder(Path::new("/data/app")),
            Path::new("/data/app/Library")
        );
    }

    #[test]
    fn writes_times_in_utc() {
        assert_eq!(utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        let leap_day = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(utc(leap_day), "2000-02-29T00:00:00Z");
        let known = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(utc(known), "2023-11-14T22:13:20Z");
        assert_eq!(utc(now()), "2026-12-17T20:12:47Z");
    }

    #[test]
    fn adds_a_patch_and_lists_it() {
        let folder = scratch("add");
        let added = add(
            &folder,
            vec![new_patch("Deep Bass", "SH-201, USER A-1")],
            now(),
        )
        .unwrap();
        assert!(added.skipped.is_empty());
        let [entry] = added.added.as_slice() else {
            panic!("{added:?}")
        };
        assert_eq!(entry.name, "Deep Bass");
        assert_eq!(entry.source, "SH-201, USER A-1");
        assert_eq!(entry.added, "2026-12-17T20:12:47Z");
        assert!(folder.join(format!("{}.json", entry.id)).is_file());
        assert_eq!(
            list(&folder),
            Listing {
                entries: vec![entry.clone()],
                unreadable: Vec::new(),
            }
        );
        assert_eq!(load(&folder, &entry.id), Ok(named("Deep Bass")));
    }

    #[test]
    fn lists_by_name_and_an_empty_folder_as_empty() {
        let folder = scratch("order");
        assert_eq!(list(&folder), Listing::default());
        add(
            &folder,
            vec![
                new_patch("soft pad", ""),
                new_patch("Deep Bass", ""),
                new_patch("Bright", ""),
            ],
            now(),
        )
        .unwrap();
        let names: Vec<String> = list(&folder)
            .entries
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert_eq!(names, ["Bright", "Deep Bass", "soft pad"]);
    }

    #[test]
    fn skips_a_patch_that_is_already_in_the_library() {
        let folder = scratch("skip");
        add(&folder, vec![new_patch("Deep Bass", "first")], now()).unwrap();
        let again = add(
            &folder,
            vec![
                new_patch("Deep Bass", "second"),
                new_patch("Soft Pad", "x"),
                new_patch("Soft Pad", "y"),
            ],
            now(),
        )
        .unwrap();
        let names: Vec<&str> = again
            .added
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, ["Soft Pad"]);
        assert_eq!(again.skipped, ["Deep Bass", "Soft Pad"]);
        assert_eq!(list(&folder).entries.len(), 2);
    }

    #[test]
    fn gives_each_patch_its_own_file() {
        let folder = scratch("ids");
        let added = add(
            &folder,
            vec![
                new_patch("One", ""),
                new_patch("Two", ""),
                new_patch("Three", ""),
            ],
            now(),
        )
        .unwrap();
        let mut ids: Vec<&str> = added.added.iter().map(|entry| entry.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn renames_a_patch_in_its_data() {
        let folder = scratch("rename");
        let id = add_one(&folder, "Deep Bass");
        assert_eq!(
            rename(&folder, &id, "Deeper Bass").unwrap().name,
            "Deeper Bass"
        );
        assert_eq!(load(&folder, &id).unwrap().name(), "Deeper Bass");
        // The synth's names: at most 12 printable ASCII characters.
        assert!(rename(&folder, &id, "Thirteen chrs").is_err());
        assert!(rename(&folder, &id, "Bäss").is_err());
        assert_eq!(list(&folder).entries[0].name, "Deeper Bass");
    }

    #[test]
    fn keeps_free_tags_once_each() {
        let folder = scratch("tags");
        let id = add_one(&folder, "Deep Bass");
        let tags = [" Bass ", "bass", "", "Mono"].map(str::to_string);
        assert_eq!(
            set_tags(&folder, &id, &tags).unwrap().tags,
            ["Bass", "Mono"]
        );
        assert_eq!(list(&folder).entries[0].tags, ["Bass", "Mono"]);
    }

    #[test]
    fn moves_a_deleted_patch_aside_under_its_name() {
        let folder = scratch("delete");
        let id = add_one(&folder, "Deep Bass");
        delete(&folder, &id).unwrap();
        assert!(list(&folder).entries.is_empty());
        let aside = folder.join(DELETED).join(format!("Deep Bass {id}.json"));
        assert!(aside.is_file());
        // Moved back by hand, it counts again, and goes aside the same way.
        let back = folder.join(format!("Deep Bass {id}.json"));
        std::fs::rename(&aside, &back).unwrap();
        let entries = list(&folder).entries;
        assert_eq!(entries[0].id, format!("Deep Bass {id}"));
        delete(&folder, &entries[0].id).unwrap();
        assert!(aside.is_file());
        assert!(delete(&folder, "missing").is_err());
    }

    #[test]
    fn names_a_deleted_file_safely() {
        // A patch name may hold characters that a file name may not.
        let folder = scratch("delete-safe");
        let id = add_one(&folder, "A/B: C*?");
        delete(&folder, &id).unwrap();
        let aside = folder.join(DELETED).join(format!("A_B_ C__ {id}.json"));
        assert!(aside.is_file());
    }

    #[test]
    fn reports_files_it_cannot_read() {
        let folder = scratch("unreadable");
        let id = add_one(&folder, "Good");
        let good = std::fs::read_to_string(folder.join(format!("{id}.json"))).unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
        write("broken.json", "{ not json");
        write(
            "other.json",
            &good.replace("SH-201 Editor patch", "Something else"),
        );
        write(
            "newer.json",
            &good.replace("\"version\": 1", "\"version\": 2"),
        );
        write("short.json", &good.replace("202020202020", ""));
        write(
            "badhex.json",
            &good.replacen("\"data\": \"", "\"data\": \"zz", 1),
        );
        write("notes.txt", "not a patch");
        let listing = list(&folder);
        assert_eq!(listing.entries.len(), 1);
        let files: Vec<&str> = listing
            .unreadable
            .iter()
            .map(|file| file.file.as_str())
            .collect();
        assert_eq!(
            files,
            [
                "badhex.json",
                "broken.json",
                "newer.json",
                "other.json",
                "short.json"
            ]
        );
        assert!(
            listing
                .unreadable
                .iter()
                .all(|file| !file.reason.is_empty())
        );
    }

    #[test]
    fn imports_the_patches_of_syx_files() {
        let folder = scratch("import-syx");
        let files = scratch("import-syx-files");
        std::fs::create_dir_all(&files).unwrap();
        let backup = BTreeMap::from([
            (UserPatch::new(1).unwrap(), named("Deep Bass")),
            (UserPatch::new(10).unwrap(), named("Soft Pad")),
        ]);
        let backup_file = files.join("SH-201 backup 2026-12-16 22-27-55.syx");
        std::fs::write(
            &backup_file,
            user_patches_to_syx(&backup, DeviceId::DEFAULT),
        )
        .unwrap();
        let added = import(&folder, &backup_file, now()).unwrap();
        let sources: Vec<&str> = added
            .added
            .iter()
            .map(|entry| entry.source.as_str())
            .collect();
        assert_eq!(
            sources,
            [
                "SH-201 backup 2026-12-16 22-27-55.syx, USER A-1",
                "SH-201 backup 2026-12-16 22-27-55.syx, USER B-2"
            ]
        );
        // A file with one patch for the temporary patch, as an export writes.
        let single = files.join("lead.syx");
        let lead = named("Test Lead").to_syx(PatchSlot::Temporary, DeviceId::DEFAULT);
        std::fs::write(&single, lead).unwrap();
        let imported = import(&folder, &single, now()).unwrap();
        assert_eq!(imported.added[0].source, "lead.syx, temporary patch");
        // The same backup again adds nothing.
        let again = import(&folder, &backup_file, now()).unwrap();
        assert!(again.added.is_empty());
        assert_eq!(again.skipped, ["Deep Bass", "Soft Pad"]);
    }

    #[test]
    fn refuses_a_file_it_cannot_import() {
        let folder = scratch("import-refused");
        let files = scratch("import-refused-files");
        std::fs::create_dir_all(&files).unwrap();
        let identity = vec![0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];
        for (name, bytes) in [
            ("notes.txt", b"text".to_vec()),
            ("empty.syx", Vec::new()),
            ("other.syx", identity),
        ] {
            let path = files.join(name);
            std::fs::write(&path, bytes).unwrap();
            assert!(import(&folder, &path, now()).is_err(), "{name}");
        }
        assert!(import(&folder, &files.join("missing.syx"), now()).is_err());
        assert!(list(&folder).entries.is_empty());
    }

    #[test]
    fn imports_each_file_on_its_own() {
        let folder = scratch("import-files");
        let files = scratch("import-files-files");
        std::fs::create_dir_all(&files).unwrap();
        let good = files.join("lead.syx");
        let lead = named("Test Lead").to_syx(PatchSlot::Temporary, DeviceId::DEFAULT);
        std::fs::write(&good, lead).unwrap();
        let bad = files.join("notes.txt");
        std::fs::write(&bad, "text").unwrap();
        let imported = import_files(&folder, &[bad, good.clone(), good], now());
        let names: Vec<&str> = imported
            .added
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, ["Test Lead"]);
        assert_eq!(imported.skipped, ["Test Lead"]);
        let [failed] = imported.failed.as_slice() else {
            panic!("{imported:?}")
        };
        assert_eq!(failed.file, "notes.txt");
        assert!(!failed.reason.is_empty());
    }

    #[test]
    fn exports_and_imports_its_own_json_with_tags_and_source() {
        let first = scratch("json-from");
        let second = scratch("json-to");
        let files = scratch("json-files");
        std::fs::create_dir_all(&files).unwrap();
        let added = add(
            &first,
            vec![new_patch("Deep Bass", "SH-201, USER A-1")],
            now(),
        )
        .unwrap();
        let id = &added.added[0].id;
        set_tags(&first, id, &["bass".to_string()]).unwrap();
        let path = files.join("Deep Bass.json");
        export(&first, id, &path).unwrap();
        let imported = import(&second, &path, now() + Duration::from_secs(60)).unwrap();
        let [entry] = imported.added.as_slice() else {
            panic!("{imported:?}")
        };
        assert_eq!(entry.name, "Deep Bass");
        assert_eq!(entry.source, "SH-201, USER A-1");
        assert_eq!(entry.tags, ["bass"]);
        assert_eq!(entry.added, "2026-12-17T20:13:47Z");
        assert_eq!(load(&second, &entry.id), load(&first, id));
    }

    #[test]
    fn exports_syx_for_the_temporary_patch() {
        let folder = scratch("export-syx");
        let files = scratch("export-syx-files");
        std::fs::create_dir_all(&files).unwrap();
        let id = add_one(&folder, "Test Lead");
        let path = files.join("Test Lead.syx");
        export(&folder, &id, &path).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            named("Test Lead").to_syx(PatchSlot::Temporary, DeviceId::DEFAULT)
        );
        assert!(export(&folder, &id, &files.join("Test Lead.mid")).is_err());
    }

    #[test]
    fn refuses_ids_that_lead_out_of_the_folder() {
        let folder = scratch("ids-escape");
        add_one(&folder, "Deep Bass");
        for id in ["../Library/x", "..\\x", "", "a/b", "C:x"] {
            assert!(load(&folder, id).is_err(), "{id}");
            assert!(delete(&folder, id).is_err(), "{id}");
        }
    }
}
