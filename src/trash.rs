//! Moves files to the trash the operating system already provides.
//!
//! Deletes land in Finder's Trash, Explorer's Recycle Bin, or the freedesktop
//! trash, so the file stays recoverable with the system file manager and shows
//! up there like any other delete. LumaView never creates its own trash folder
//! next to the image.

use std::path::{Path, PathBuf};

/// A file that was moved to the system trash, kept on the undo stack.
#[derive(Debug, Clone)]
pub(crate) struct TrashedFile {
    /// Where the file lived before it was trashed.
    pub(crate) original: PathBuf,
    location: platform::Location,
}

/// Moves `path` into the system trash without copying or re-encoding it.
pub(crate) fn move_to_trash(path: &Path) -> std::io::Result<TrashedFile> {
    let location = platform::move_to_trash(path)?;
    Ok(TrashedFile {
        original: path.to_path_buf(),
        location,
    })
}

/// Puts a trashed file back at its original path.
pub(crate) fn restore(trashed: &TrashedFile) -> std::io::Result<()> {
    if let Some(parent) = trashed.original.parent() {
        std::fs::create_dir_all(parent)?;
    }
    platform::restore(&trashed.original, &trashed.location)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::CString;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr::NonNull;

    use objc2::rc::Retained;
    use objc2_foundation::{NSFileManager, NSURL};

    /// macOS reports the exact destination inside the Trash, which turns undo
    /// into a plain rename back to the original path.
    #[derive(Debug, Clone)]
    pub(super) struct Location {
        path_in_trash: PathBuf,
    }

    pub(super) fn move_to_trash(path: &Path) -> io::Result<Location> {
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        let c_path = CString::new(absolute.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains a NUL byte"))?;
        let pointer =
            NonNull::new(c_path.as_ptr().cast_mut()).expect("CString pointer is never null");
        // SAFETY: `pointer` is a valid NUL-terminated C string that outlives the call.
        let url = unsafe {
            NSURL::fileURLWithFileSystemRepresentation_isDirectory_relativeToURL(
                pointer, false, None,
            )
        };

        let mut trashed: Option<Retained<NSURL>> = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut trashed))
            .map_err(|error| io::Error::other(error.localizedDescription().to_string()))?;

        let path_in_trash = trashed
            .and_then(|url| url.path())
            .map(|path| PathBuf::from(path.to_string()))
            .ok_or_else(|| io::Error::other("macOS did not report the trash location"))?;
        Ok(Location { path_in_trash })
    }

    pub(super) fn restore(original: &Path, location: &Location) -> io::Result<()> {
        std::fs::rename(&location.path_in_trash, original)
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::io;
    use std::path::Path;

    use ::trash as system_trash;

    /// Windows and the freedesktop trash index the file themselves, so undo
    /// only needs the original name and folder to find the entry again.
    #[derive(Debug, Clone)]
    pub(super) struct Location;

    pub(super) fn move_to_trash(path: &Path) -> io::Result<Location> {
        system_trash::delete(path).map_err(to_io_error)?;
        Ok(Location)
    }

    pub(super) fn restore(original: &Path, _location: &Location) -> io::Result<()> {
        let name = original
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
        let parent = original.parent().map(|parent| {
            parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf())
        });

        let mut candidates: Vec<system_trash::TrashItem> = system_trash::os_limited::list()
            .map_err(to_io_error)?
            .into_iter()
            .filter(|item| item.name.as_os_str() == name)
            .filter(|item| match &parent {
                Some(parent) => item.original_parent == *parent,
                None => true,
            })
            .collect();

        // Undo restores the newest matching entry, which is the one just deleted.
        candidates.sort_by_key(|item| item.time_deleted);
        let Some(item) = candidates.pop() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "file is no longer in the system trash",
            ));
        };
        system_trash::os_limited::restore_all([item]).map_err(to_io_error)
    }

    fn to_io_error(error: system_trash::Error) -> io::Error {
        io::Error::other(error.to_string())
    }
}
