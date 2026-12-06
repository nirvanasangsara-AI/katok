use crate::{Error, Result};
use rusqlite::Connection;
use std::path::Path;

mod model;
mod parent;
mod read;
mod schema;
mod write;

pub use model::{ChunkDraft, DeletedMessage, ParentChunkDraft, StoredMessage};
pub use read::{RAW_MESSAGES_FOR_CHAT_SINCE_QUERY, TAIL_REBUILD_START_QUERY};
pub use write::{
    DELETE_CHAT_CHUNKS_STATEMENTS, DELETE_REPLY_EDGES_FOR_CHAT, INSERT_CHUNK_PARENT_REFS_FOR_CHAT,
    INSERT_REPLY_EDGES_FOR_CHAT, RESOLVE_REPLY_EDGES_FOR_CHAT, SCOPED_REF_REBUILD_STATEMENTS,
};

pub struct Archive {
    pub(super) conn: Connection,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if parent.as_os_str().is_empty() {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "archive path needs a parent directory",
                )));
            }
            crate::paths::ensure_private_dir(parent)?;
        }
        let conn = crate::paths::open_private_sqlite(path)?;
        let archive = Self { conn };
        schema::migrate(&archive.conn)?;
        Ok(archive)
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Run `work` inside a single SQLite transaction, rolling back if it fails.
    ///
    /// Without this every statement commits on its own, so a sync paid one journal fsync per
    /// row — and a sync that died midway left the archive partially written with nothing to roll
    /// back to.
    pub fn in_transaction<T, E>(
        &self,
        work: impl FnOnce() -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<Error>,
    {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| E::from(Error::Sql(err)))?;
        let value = work()?;
        tx.commit().map_err(|err| E::from(Error::Sql(err)))?;
        Ok(value)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn archive_file_is_owner_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("archive.sqlite3");
        let archive = Archive::open(&path).expect("open archive");
        drop(archive);

        let mode = std::fs::metadata(&path)
            .expect("archive metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn archive_refuses_a_symbolic_link() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().expect("tempdir");
        let data_dir = dir.path().join("data");
        std::fs::create_dir(&data_dir).expect("data dir");
        let external = dir.path().join("external.sqlite3");
        std::fs::write(&external, []).expect("external file");
        let archive_path = data_dir.join("archive.sqlite3");
        symlink(&external, &archive_path).expect("archive symlink");

        assert!(
            Archive::open(&archive_path).is_err(),
            "the archive must never follow a symbolic link"
        );
        assert_eq!(
            std::fs::read(&external).expect("external bytes"),
            b"",
            "opening the archive must not replace the symlink target"
        );
    }
}
