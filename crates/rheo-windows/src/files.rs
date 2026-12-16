use std::collections::VecDeque;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_SYSTEM,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Programs, FOLDERID_UserProgramFiles, FOLDERID_Videos, KF_FLAG_CREATE,
    SHGetKnownFolderPath,
};
use windows_sys::core::GUID;

/// A disk with more than this would take too much memory and time.
const LIMIT: usize = 50_000;

/// Folders with one of these are the work of a program, with thousands of files
/// that nobody looks for by name.
const PROJECTS: [&str; 4] = [".git", "Cargo.toml", "package.json", "pyvenv.cfg"];

/// A file or a folder of the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserFile {
    /// Its name.
    pub name: String,
    /// Name of the folder that has it.
    pub folder: String,
    /// Where it is.
    pub path: String,
}

/// What there is in the folders of the user: desktop, documents, downloads,
/// pictures, music and videos. Reads names, never contents. Hidden files and
/// the insides of programming projects are left out. It may take a while: do
/// not call it from a thread that has windows to attend to.
pub fn user_files() -> Vec<UserFile> {
    let folders = [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Music,
        FOLDERID_Videos,
    ];
    let folders = folders.into_iter().filter_map(|id| known(id, 0));
    list(folders.collect(), LIMIT)
}

/// Where the programs of the current user go.
pub fn programs_folder() -> Option<PathBuf> {
    known(FOLDERID_UserProgramFiles, KF_FLAG_CREATE as u32)
}

/// Folder with the entries that the current user has in the Start menu.
pub fn start_menu_folder() -> Option<PathBuf> {
    known(FOLDERID_Programs, KF_FLAG_CREATE as u32)
}

fn known(id: GUID, flags: u32) -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: `id` and `path` are live; null asks for the current user.
    // Whatever it returns is released once, also after a failure.
    unsafe {
        let result = SHGetKnownFolderPath(&id, flags, null_mut(), &mut path);
        let found = (result == 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|index| *path.add(*index) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(path, length))
        });
        CoTaskMemFree(path.cast());
        found.map(PathBuf::from)
    }
}

/// The closest to the start go first, in case there are too many.
fn list(mut pending: VecDeque<PathBuf>, limit: usize) -> Vec<UserFile> {
    let mut found = Vec::new();
    while let Some(folder) = pending.pop_front() {
        // Without permission there is nothing to offer.
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        let entries: Vec<_> = entries.flatten().collect();
        let is_project = |entry: &fs::DirEntry| {
            let name = entry.file_name();
            PROJECTS.iter().any(|mark| name == *mark)
        };
        if entries.iter().any(is_project) {
            continue;
        }
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(attributes) = entry.metadata().map(|data| data.file_attributes()) else {
                continue;
            };
            let hidden = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM;
            if attributes & hidden != 0 || name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if found.len() == limit {
                return found;
            }
            let path = entry.path();
            found.push(UserFile {
                name,
                folder: last(&folder),
                path: path.to_string_lossy().into_owned(),
            });
            // A link could lead back to where it is. The files of OneDrive that
            // are not downloaded are not folders, and their names cost nothing.
            let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                && entry.file_type().is_ok_and(|kind| kind.is_symlink());
            if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 && !link {
                pending.push_back(path);
            }
        }
    }
    found
}

fn last(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_person_looks_for_is_listed() {
        let root = std::env::temp_dir().join(format!("rheo-files-{}", std::process::id()));
        for folder in ["letters/old", "project/src", "node_modules", ".cache"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in [
            "letters/a.txt",
            "letters/old/b.txt",
            "project/Cargo.toml",
            "project/src/c.rs",
            "node_modules/d.js",
            ".cache/e",
            ".f",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        let names = |limit| {
            let files = list([root.clone()].into(), limit);
            let mut names: Vec<_> = files.into_iter().map(|f| (f.folder, f.name)).collect();
            names.sort();
            names
        };
        let root_name = last(&root);
        let expected = [
            ("letters", "a.txt"),
            ("letters", "old"),
            ("old", "b.txt"),
            (root_name.as_str(), "letters"),
            (root_name.as_str(), "project"),
        ];
        let expected = expected.map(|(folder, name)| (folder.to_owned(), name.to_owned()));
        assert_eq!(names(LIMIT), expected);
        assert_eq!(names(2).len(), 2);
        fs::remove_dir_all(&root).unwrap();
    }
}
