//! Backups on disk (Task 23): the editor's folder of backups, saving one as
//! a `.syx` file, and reading one back for a restore.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sh201_core::map::UserPatch;
use sh201_core::patch::{Patch, user_patches_from_syx, user_patches_to_syx};
use sh201_core::sysex::DeviceId;

const EXTENSION: &str = "syx";

/// A backup in the editor's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupFile {
    /// The file name without `.syx`.
    pub name: String,
    pub path: String,
}

/// The editor's folder of backups, in the user's documents.
pub fn folder(documents: &Path) -> PathBuf {
    documents.join("SH-201 Editor").join("Backups")
}

/// The backups in a folder, newest first, as their names begin with the
/// date and time. A missing folder has none.
pub fn list(folder: &Path) -> Vec<BackupFile> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<BackupFile> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let syx = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION));
            let name = path.file_stem()?.to_str()?.to_string();
            (syx && path.is_file()).then(|| BackupFile {
                name,
                path: path.to_string_lossy().into_owned(),
            })
        })
        .collect();
    files.sort_by(|first, second| second.name.cmp(&first.name));
    files
}

/// Whether a file name is not empty and leads nowhere else.
pub fn is_plain_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.contains("..")
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || " -_.()".contains(character))
}

/// Saves patches as `<name>.syx` in `folder`, which it creates. It never
/// overwrites a file, and refuses a name that is empty or leads elsewhere.
pub fn save(
    folder: &Path,
    name: &str,
    patches: &BTreeMap<UserPatch, Patch>,
) -> Result<PathBuf, String> {
    if !is_plain_name(name) {
        return Err(format!("{name:?} is not a plain file name"));
    }
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(format!("{name}.{EXTENSION}"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    file.write_all(&user_patches_to_syx(patches, DeviceId::DEFAULT))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// The user patches of a backup file, or why it cannot be restored.
pub fn load(path: &Path) -> Result<BTreeMap<UserPatch, Patch>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    user_patches_from_syx(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sh201_core::map::UserPatch;
    use sh201_core::patch::Patch;

    use super::*;

    /// A new, empty folder for one test.
    fn scratch(test: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("sh201-backup-{test}-{}", std::process::id()));
        let _gone = std::fs::remove_dir_all(&folder);
        folder
    }

    fn patches() -> BTreeMap<UserPatch, Patch> {
        let mut named = Patch::new();
        named.set_name("Kept").unwrap();
        BTreeMap::from([(UserPatch::new(4).unwrap(), named)])
    }

    #[test]
    fn keeps_backups_in_the_editors_folder_in_documents() {
        assert_eq!(
            folder(Path::new("/home/me/Documents")),
            Path::new("/home/me/Documents/SH-201 Editor/Backups")
        );
    }

    #[test]
    fn saves_a_backup_and_reads_it_back() {
        let folder = scratch("round-trip");
        let path = save(&folder, "SH-201 backup 2026-12-16 21-50-03", &patches()).unwrap();
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("SH-201 backup 2026-12-16 21-50-03.syx")
        );
        assert_eq!(load(&path), Ok(patches()));
        assert_eq!(
            list(&folder),
            vec![BackupFile {
                name: "SH-201 backup 2026-12-16 21-50-03".to_string(),
                path: path.to_string_lossy().into_owned(),
            }]
        );
    }

    #[test]
    fn lists_the_newest_backup_first_and_only_syx_files() {
        let folder = scratch("list");
        save(&folder, "SH-201 backup 2026-12-15 10-00-00", &patches()).unwrap();
        save(&folder, "SH-201 backup 2026-12-16 09-00-00", &patches()).unwrap();
        std::fs::write(folder.join("notes.txt"), "not a backup").unwrap();
        let names: Vec<String> = list(&folder).into_iter().map(|file| file.name).collect();
        assert_eq!(
            names,
            [
                "SH-201 backup 2026-12-16 09-00-00",
                "SH-201 backup 2026-12-15 10-00-00"
            ]
        );
        assert!(list(&folder.join("missing")).is_empty());
    }

    #[test]
    fn never_overwrites_a_file_or_writes_outside_the_folder() {
        let folder = scratch("refuse");
        save(&folder, "Twice", &patches()).unwrap();
        assert!(save(&folder, "Twice", &patches()).is_err());
        assert!(save(&folder, "../Escape", &patches()).is_err());
        assert!(save(&folder, "", &patches()).is_err());
    }

    #[test]
    fn refuses_a_file_that_is_not_a_backup() {
        let folder = scratch("foreign");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("other.syx");
        std::fs::write(&path, [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7, 0x00]).unwrap();
        assert!(load(&path).is_err());
        assert!(load(&folder.join("missing.syx")).is_err());
    }
}
