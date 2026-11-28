//! Where a backup folder keeps its files: a directory on the desktop, or on a phone a folder the
//! system's storage framework reaches (the app implements [`Place`] for it). [`crate::Folder`]
//! names, counts and rotates the files; a place only lists, reads, writes and removes them.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A file in a backup folder, as its place lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// What the place finds the file again by: a directory's file name, a document's URI.
    pub id: String,
    /// When it was last written: of two made within a minute, the later written is the newer.
    pub written: SystemTime,
}

/// Where a backup folder keeps its files.
pub trait Place: Send + Sync {
    /// The files in the folder; none when it is not there yet.
    fn entries(&self) -> io::Result<Vec<Entry>>;

    /// At most `len` first bytes of the file `id`: fewer when it is shorter.
    fn read_start(&self, id: &str, len: usize) -> io::Result<Vec<u8>>;

    /// Writes `bytes` as the new file `name`, whole or not at all: under another name first, then
    /// renamed, so a file under `name` is never half written; never over a file of that name.
    /// Makes the folder when it can.
    fn write_whole(&self, name: &str, bytes: &[u8]) -> io::Result<()>;

    fn remove(&self, id: &str) -> io::Result<()>;

    /// The folder as a person knows it, for messages: its path, the name the system shows.
    fn shown(&self) -> String;
}

/// A directory: the desktop's backup folder.
#[derive(Debug)]
pub(crate) struct Directory(pub(crate) PathBuf);

impl Directory {
    fn path_of(&self, id: &str) -> PathBuf {
        self.0.join(id)
    }
}

impl Place for Directory {
    fn entries(&self) -> io::Result<Vec<Entry>> {
        let listing = match fs::read_dir(&self.0) {
            Ok(listing) => listing,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut entries = Vec::new();
        for entry in listing {
            let entry = entry?;
            // A name that is not UTF-8 is no name caldr gives.
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let written = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            entries.push(Entry {
                id: name.clone(),
                name,
                written,
            });
        }
        Ok(entries)
    }

    fn read_start(&self, id: &str, len: usize) -> io::Result<Vec<u8>> {
        let file = File::open(self.path_of(id))?;
        // As much room as the file needs, never `len` itself: that is a backup's largest size.
        let size = file.metadata().map_or(0, |metadata| metadata.len());
        let mut start = Vec::with_capacity(usize::try_from(size).unwrap_or(len).min(len));
        file.take(u64::try_from(len).unwrap_or(u64::MAX))
            .read_to_end(&mut start)?;
        Ok(start)
    }

    fn write_whole(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let target = self.0.join(name);
        let partial = self.0.join(format!("{name}.partial"));
        let written = write_synced(&partial, bytes).and_then(|()| place_new(&partial, &target));
        // After a hard link the partial file is a second name for the backup; otherwise a leftover.
        let _ = fs::remove_file(&partial);
        written
    }

    fn remove(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.path_of(id))
    }

    fn shown(&self) -> String {
        self.0.display().to_string()
    }
}

/// Gives the file `partial` the name `target`, never over a file: a hard link fails where the
/// name is taken, on every file system and whatever its rules for case and Unicode. A file system
/// without hard links (FAT) gets a rename once no file is seen under the name.
fn place_new(partial: &Path, target: &Path) -> io::Result<()> {
    match fs::hard_link(partial, target) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists && !target.exists() => {
            fs::rename(partial, target)
        }
        linked => linked,
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
