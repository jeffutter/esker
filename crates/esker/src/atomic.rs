//! Output files that appear whole or not at all: write beside the destination, then rename into
//! place.
//!
//! Callers see `write` for bytes they hold, and `Staged` for a file that another program writes
//! or that must be published together with another one. The temporary name is unique, so two
//! writers of one path never share a file and the last rename wins. A destination that is never
//! committed keeps its old content.

use std::fs::Permissions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tempfile::TempPath;

/// A destination being written under a temporary name. Dropping it without `commit` removes the
/// temporary file.
pub struct Staged {
    dest: PathBuf,
    /// `None` when the destination is written in place.
    temp: Option<TempPath>,
}

impl Staged {
    /// Creates an empty temporary file in the directory of `dest`, which must exist. Its name
    /// starts with `.` and keeps the extension of `dest`, from which ffmpeg picks the container.
    ///
    /// A device, pipe or standard stream cannot be replaced by a rename, so it is written in
    /// place. A symlink stays a link and its target is replaced.
    pub fn new(dest: &Path) -> io::Result<Staged> {
        let in_place = |dest: &Path| Staged {
            dest: dest.to_path_buf(),
            temp: None,
        };
        // With standard output redirected to a file these look like regular files, but their
        // directory takes no new ones.
        if dest == "/dev/stdout" || dest == "/dev/stderr" || dest.starts_with("/dev/fd") {
            return Ok(in_place(dest));
        }
        let is_link = dest.is_symlink();
        let dest = match std::fs::metadata(dest) {
            Ok(m) if m.is_dir() => return Err(io::ErrorKind::IsADirectory.into()),
            Ok(m) if !m.is_file() => return Ok(in_place(dest)),
            Ok(_) if is_link => std::fs::canonicalize(dest)?,
            Ok(_) => dest.to_path_buf(),
            // A link to nothing: writing through it creates the target.
            Err(e) if e.kind() == io::ErrorKind::NotFound && is_link => return Ok(in_place(dest)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => dest.to_path_buf(),
            Err(e) => return Err(e),
        };
        let name = dest.file_name().ok_or(io::ErrorKind::InvalidFilename)?;
        // Cut a long name so the temporary one stays within the filesystem's limit.
        let stem: String = name.to_string_lossy().chars().take(48).collect();
        let suffix = dest
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let dir = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let temp = tempfile::Builder::new()
            .prefix(&format!(".{stem}."))
            .suffix(&suffix)
            // tempfile defaults to 0600; with 0666 the umask applies, as for any new file.
            .permissions(Permissions::from_mode(0o666))
            .tempfile_in(dir)?
            .into_temp_path();
        Ok(Staged {
            dest,
            temp: Some(temp),
        })
    }

    /// Where to write the content.
    pub fn path(&self) -> &Path {
        self.temp.as_deref().unwrap_or(&self.dest)
    }

    /// Puts the written file at the destination, replacing what was there.
    pub fn commit(self) -> io::Result<()> {
        match self.temp {
            Some(temp) => temp.persist(&self.dest).map_err(|e| e.error),
            None => Ok(()),
        }
    }
}

/// Replaces the content of `dest` with `bytes`. Its directory must exist.
pub fn write(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let staged = Staged::new(dest)?;
    std::fs::write(staged.path(), bytes)?;
    staged.commit()
}
