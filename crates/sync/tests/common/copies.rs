//! A device's backup folder for the copy tests, and a connection whose one side writes slowly.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use caldr_backup::{Folder, MAX_BACKUP_SIZE};
use caldr_sync::{Copies, FrameWrite};
use jiff::Timestamp;

use super::{Peer, Running, Writer, connection};

/// The app's copies, over a backup folder in the device's own test folder.
pub struct FolderCopies {
    pub folder: Folder,
    pub path: PathBuf,
    keeping: AtomicBool,
}

impl Copies for FolderCopies {
    fn keeping(&self) -> bool {
        self.keeping.load(Ordering::SeqCst)
    }

    fn held(&self) -> Result<Vec<String>, String> {
        self.folder
            .backup_names()
            .map_err(|error| error.to_string())
    }

    fn offered(&self) -> Result<Vec<String>, String> {
        self.folder.offered().map_err(|error| error.to_string())
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        self.folder
            .read_backup(name)
            .map_err(|error| error.to_string())
    }

    fn max_size(&self) -> usize {
        usize::try_from(MAX_BACKUP_SIZE).unwrap()
    }

    fn keep(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.folder
            .keep_copy(name, bytes, Timestamp::now())
            .map_err(|error| error.to_string())
    }
}

impl Peer {
    /// Gives the engine this device's backup folder, keeping copies or not; sessions say so.
    pub fn backup_folder(&self, keeping: bool) -> Arc<FolderCopies> {
        let path = self.folder().join("backups");
        let copies = Arc::new(FolderCopies {
            folder: Folder::new(&path),
            path,
            keeping: AtomicBool::new(keeping),
        });
        self.engine.keep_copies_in(copies.clone());
        self.engine.copies_changed();
        copies
    }

    /// Names this device the backup device, as the calendar's choice.
    pub fn make_backups(&self) {
        let me = self.key().to_string();
        self.change(|store| store.set_backup_device(&me).unwrap());
    }
}

/// This moment `days` days ago.
pub fn days_ago(days: i64) -> Timestamp {
    Timestamp::now()
        .checked_sub(jiff::SignedDuration::from_hours(24 * days))
        .unwrap()
}

/// An age file of `len` bytes, its bytes told apart by `seed`.
pub fn sealed(len: usize, seed: u8) -> Vec<u8> {
    let mut bytes = b"age-encryption.org/v1\n".to_vec();
    bytes.extend((0..len - bytes.len()).map(|n| u8::try_from(n % 251).unwrap() ^ seed));
    bytes
}

/// The file `name` in `folder` once it is there, waiting at most `within`.
pub async fn arrives(folder: &Path, name: &str, within: Duration) -> Vec<u8> {
    let path = folder.join(name);
    tokio::time::timeout(within, async {
        loop {
            if let Ok(bytes) = std::fs::read(&path) {
                return bytes;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{name} did not arrive"))
}

/// A writer that waits `delay` before each frame, counting them.
pub struct Slow {
    inner: Writer,
    delay: Duration,
    pub written: Arc<AtomicUsize>,
}

impl FrameWrite for Slow {
    async fn write_frame(&mut self, frame: &[u8]) -> std::io::Result<()> {
        tokio::time::sleep(self.delay).await;
        self.written.fetch_add(1, Ordering::SeqCst);
        self.inner.write_frame(frame).await
    }
}

/// `calling` opens a session with `answering`, its frames each `delay` late; both run. Answers
/// how many frames `calling` wrote so far, as it goes.
pub async fn connect_slowly(
    calling: &Peer,
    answering: &Peer,
    delay: Duration,
) -> (Running, Arc<AtomicUsize>) {
    let ((call_read, call_write), (answer_read, answer_write)) = connection();
    let written = Arc::new(AtomicUsize::new(0));
    let slow = Slow {
        inner: call_write,
        delay,
        written: written.clone(),
    };
    let (called, answered) = tokio::join!(
        calling.engine.connect(call_read, slow, answering.key()),
        answering.engine.accept(answer_read, answer_write, None),
    );
    let running = Running(vec![
        tokio::spawn(called.unwrap().run()),
        tokio::spawn(answered.unwrap().run()),
    ]);
    (running, written)
}
