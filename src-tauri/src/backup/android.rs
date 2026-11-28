//! A phone's backup folder, through caldr's Kotlin `BackupFolderPlugin`: the system's folder picker
//! (`ACTION_OPEN_DOCUMENT_TREE`), whose grant Android keeps across restarts, and the files in the
//! folder granted, reached through the storage framework. Files written there belong to the
//! storage, not to caldr: they stay when caldr is uninstalled. A reinstalled caldr, or one whose
//! grant was taken back, can no longer reach the folder and asks for it again.
//!
//! The plugin lists, creates, opens, renames and removes documents off the UI thread; the bytes go
//! through the file descriptor it opens on a document. `caldr-backup` names and rotates them.

use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::os::fd::{FromRawFd as _, RawFd};
use std::time::{Duration, SystemTime};

use caldr_backup::{Entry, Folder, Place};
use serde::{Deserialize, Serialize};
use tauri::plugin::{PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

use super::FOLDER;
use crate::error::{AppError, BackupFailure};

struct BackupFolderPlugin(PluginHandle<Wry>);

pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("caldr-backup-folder")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.webry.caldr", "BackupFolderPlugin")?;
            app.manage(BackupFolderPlugin(handle));
            Ok(())
        })
        .build()
}

/// Runs the plugin's `command`; waits on Kotlin, so never on the main thread.
fn run<T: serde::de::DeserializeOwned>(
    app: &AppHandle,
    command: &str,
    payload: impl Serialize,
) -> io::Result<T> {
    let plugin = app
        .try_state::<BackupFolderPlugin>()
        .ok_or_else(|| io::Error::other("the backup folder plugin is not loaded"))?;
    plugin
        .0
        .run_mobile_plugin(command, payload)
        .map_err(|error| io::Error::other(error.to_string()))
}

/// The system's folder picker, opening at the folder chosen before (`previous`, a granted
/// folder's URI) while it is there, else at `Documents/caldr`. Answers the folder picked, its grant
/// kept, or `None` when the picker was cancelled; the grant before stays until [`release`].
pub(super) fn choose(app: &AppHandle, previous: Option<&str>) -> Result<Option<String>, AppError> {
    #[derive(Serialize)]
    struct Ask<'a> {
        previous: Option<&'a str>,
        suggested: &'static str,
    }
    #[derive(Deserialize)]
    struct Answer {
        uri: Option<String>,
    }
    let answer: Answer = run(
        app,
        "chooseFolder",
        Ask {
            previous,
            suggested: FOLDER,
        },
    )
    .map_err(|error| {
        eprintln!("caldr backup: the folder picker failed: {error}");
        AppError::Backup {
            reason: BackupFailure::Failed {
                message: "Couldn't use that folder".to_owned(),
            },
        }
    })?;
    Ok(answer.uri)
}

/// Gives back the grant of the folder `tree`, no longer the backup folder; a failure is logged.
pub(super) fn release(app: &AppHandle, tree: &str) {
    if let Err(error) = run::<()>(app, "release", Tree { tree }) {
        eprintln!("caldr backup: couldn't give back the old backup folder: {error}");
    }
}

/// The folder granted as `tree` (its URI) when caldr can still reach it (the grant is held and the
/// folder is there), `None` when it can't: the grant was taken back or the folder deleted. An
/// error when the plugin did not answer, which says nothing about the folder.
pub(super) fn reach(app: &AppHandle, tree: &str) -> io::Result<Option<Folder>> {
    #[derive(Deserialize)]
    struct Answer {
        name: Option<String>,
    }
    let answer: Answer = run(app, "folder", Tree { tree })?;
    Ok(answer.name.map(|name| {
        Folder::at(Documents {
            app: app.clone(),
            tree: tree.to_owned(),
            name,
        })
    }))
}

/// A folder granted through the system's picker; its files are found by their documents' URIs.
struct Documents {
    app: AppHandle,
    /// The folder's tree URI, as the picker granted it.
    tree: String,
    /// The folder as the phone shows it: `Documents/caldr`.
    name: String,
}

#[derive(Serialize)]
struct Tree<'a> {
    tree: &'a str,
}

#[derive(Serialize)]
struct Named<'a> {
    tree: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
struct Document<'a> {
    id: &'a str,
}

#[derive(Serialize)]
struct Rename<'a> {
    id: &'a str,
    name: &'a str,
}

#[derive(Deserialize)]
struct Created {
    id: String,
}

impl Documents {
    /// The document `id` opened in `mode` (`r`, `wt`), through the descriptor Kotlin opened.
    fn open(&self, id: &str, mode: &str) -> io::Result<File> {
        #[derive(Serialize)]
        struct Ask<'a> {
            id: &'a str,
            mode: &'a str,
        }
        #[derive(Deserialize)]
        struct Opened {
            fd: RawFd,
        }
        let opened: Opened = run(&self.app, "open", Ask { id, mode })?;
        #[expect(unsafe_code, reason = "a descriptor Kotlin detached and handed over")]
        // SAFETY: Kotlin detached the descriptor from its ParcelFileDescriptor just now and
        // answered it to this call alone: nothing else owns or closes it.
        let file = unsafe { File::from_raw_fd(opened.fd) };
        Ok(file)
    }

    /// `bytes` into the new document `id`, flushed to the storage.
    fn fill(&self, id: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.open(id, "wt")?;
        file.write_all(bytes)?;
        file.sync_all()
    }
}

impl Place for Documents {
    fn entries(&self) -> io::Result<Vec<Entry>> {
        #[derive(Deserialize)]
        struct Listed {
            name: String,
            id: String,
            /// Milliseconds since 1970; 0 when the storage does not say.
            written: u64,
        }
        #[derive(Deserialize)]
        struct Answer {
            files: Vec<Listed>,
        }
        let answer: Answer = run(&self.app, "list", Tree { tree: &self.tree })?;
        Ok(answer
            .files
            .into_iter()
            .map(|file| Entry {
                name: file.name,
                id: file.id,
                written: SystemTime::UNIX_EPOCH + Duration::from_millis(file.written),
            })
            .collect())
    }

    fn read_start(&self, id: &str, len: usize) -> io::Result<Vec<u8>> {
        let file = self.open(id, "r")?;
        // As much room as the file needs, never `len` itself: that is a backup's largest size.
        let size = file.metadata().map_or(0, |metadata| metadata.len());
        let mut start = Vec::with_capacity(usize::try_from(size).unwrap_or(len).min(len));
        file.take(u64::try_from(len).unwrap_or(u64::MAX))
            .read_to_end(&mut start)?;
        Ok(start)
    }

    /// The storage framework has no atomic replace: the bytes go into `<name>.partial`, which is
    /// renamed once they are all written, and removed when anything fails. A name caldr does not
    /// give never counts as a backup, so a partial file left by a crash is never one. A provider
    /// that renames to another name than asked (`… (1).age` beside a file named alike) fails the
    /// write, its file removed: rotation would never count it.
    fn write_whole(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        #[derive(Deserialize)]
        struct Renamed {
            id: String,
            name: String,
        }
        let partial = format!("{name}.partial");
        let created: Created = run(
            &self.app,
            "create",
            Named {
                tree: &self.tree,
                name: &partial,
            },
        )?;
        let renamed = self.fill(&created.id, bytes).and_then(|()| {
            run::<Renamed>(
                &self.app,
                "rename",
                Rename {
                    id: &created.id,
                    name,
                },
            )
        });
        let (left, written) = match renamed {
            Ok(renamed) if renamed.name == name => return Ok(()),
            Ok(renamed) => (
                renamed.id,
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "the backup folder kept {name} as {:?}, beside a file named alike",
                        renamed.name
                    ),
                )),
            ),
            Err(error) => (created.id, Err(error)),
        };
        if let Err(error) = self.remove(&left) {
            eprintln!("caldr backup: couldn't remove {partial}: {error}");
        }
        written
    }

    fn remove(&self, id: &str) -> io::Result<()> {
        run::<()>(&self.app, "remove", Document { id })
    }

    fn shown(&self) -> String {
        self.name.clone()
    }
}
