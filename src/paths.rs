use crate::{Error, Result};
use std::path::{Component, Path, PathBuf};

pub fn default_data_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or(Error::HomeDirUnavailable)?;
    Ok(home
        .join("Library")
        .join("Application Support")
        .join("katok"))
}

pub fn ensure_private_dir(path: &std::path::Path) -> Result<()> {
    if is_shared_system_dir(path)? {
        return Err(Error::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "refusing to use shared directory {} for private katok data",
                path.display()
            ),
        )));
    }
    std::fs::create_dir_all(path).map_err(Error::Io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path).map_err(Error::Io)?.permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(path, permissions).map_err(Error::Io)?;
    }
    Ok(())
}

/// Resolve `configured` as a real directory that stays strictly inside `data_dir`.
///
/// Relative values are joined onto `data_dir`. The final path must not be a
/// symlink. Following that link would make index writes and `wipe-index` use
/// some other directory as the semantic index, including one that also holds
/// unrelated files. Ancestor links are still resolved so the containment check
/// sees the real path.
pub fn resolve_inside_data_dir(data_dir: &Path, configured: &Path) -> Result<PathBuf> {
    let candidate = if configured.is_absolute() {
        configured.to_path_buf()
    } else {
        data_dir.join(configured)
    };
    if is_symlink(&candidate)? {
        return Err(Error::InvalidSemanticPath(configured.to_path_buf()));
    }
    let root = data_dir.canonicalize().map_err(Error::Io)?;
    let resolved = resolve_with_missing_suffix(&candidate)?;
    if resolved == root || !resolved.starts_with(&root) {
        return Err(Error::InvalidSemanticPath(configured.to_path_buf()));
    }
    Ok(resolved)
}

/// Confirm `candidate` exists and its canonical path is strictly inside `root`.
///
/// A missing candidate is not an escape. A symlink to another directory is
/// canonicalized before the check, which is what stops `wipe-index` from
/// deleting a tree outside the data directory.
pub fn ensure_deletable_child(root: &Path, candidate: &Path) -> Result<()> {
    if !candidate.exists() {
        return Ok(());
    }
    let root = root.canonicalize().map_err(Error::Io)?;
    let target = candidate.canonicalize().map_err(Error::Io)?;
    if target == root || !target.starts_with(&root) {
        return Err(Error::InvalidSemanticPath(candidate.to_path_buf()));
    }
    Ok(())
}

/// Open or create a SQLite file without following a symlink, then restrict it
/// to the owner. Used for the message archive and the vector store, both of
/// which hold conversation text.
pub(crate) fn open_private_sqlite(path: &Path) -> Result<rusqlite::Connection> {
    let open_path = sqlite_open_path(path)?;
    let conn = rusqlite::Connection::open_with_flags(
        &open_path,
        rusqlite::OpenFlags::default() | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(Error::Sql)?;
    tighten_private_file(&open_path)?;
    Ok(conn)
}

pub(crate) fn create_private_file(path: &Path) -> Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(Error::Io)
}

pub(crate) fn tighten_private_file(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path).map_err(Error::Io)?.permissions();
        permissions.set_mode(0o600);
        std::fs::set_permissions(path, permissions).map_err(Error::Io)?;
    }
    Ok(())
}

fn is_symlink(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.file_type().is_symlink()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(Error::Io(err)),
    }
}

pub(crate) fn sqlite_open_path(path: &Path) -> Result<PathBuf> {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if parent.as_os_str().is_empty() => Ok(PathBuf::from(name)),
        (Some(parent), Some(name)) => {
            if !parent.exists() {
                return Ok(path.to_path_buf());
            }
            // Canonicalize only the parent. macOS exposes `/var` as a symlink
            // to `/private/var`, including in temporary paths, and SQLite's
            // NOFOLLOW flag should judge the database entry itself.
            Ok(parent.canonicalize().map_err(Error::Io)?.join(name))
        }
        _ => Ok(path.to_path_buf()),
    }
}

fn is_shared_system_dir(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let canonical = path.canonicalize().map_err(Error::Io)?;
    Ok(protected_dirs()
        .iter()
        .any(|protected| protected == &canonical))
}

fn protected_dirs() -> Vec<PathBuf> {
    let candidates = vec![
        PathBuf::from("/"),
        PathBuf::from("/tmp"),
        PathBuf::from("/var"),
        PathBuf::from("/var/tmp"),
        PathBuf::from("/private"),
        PathBuf::from("/private/tmp"),
        PathBuf::from("/private/var"),
        PathBuf::from("/private/var/tmp"),
        PathBuf::from("/usr"),
        PathBuf::from("/usr/local"),
        PathBuf::from("/home"),
        PathBuf::from("/Users"),
        PathBuf::from("/opt"),
        PathBuf::from("/etc"),
        PathBuf::from("/bin"),
        PathBuf::from("/sbin"),
        PathBuf::from("/dev"),
        PathBuf::from("/proc"),
        PathBuf::from("/sys"),
        PathBuf::from("/System"),
        PathBuf::from("/Library"),
        PathBuf::from("/Applications"),
    ];
    let mut resolved = Vec::new();
    for candidate in candidates {
        if let Ok(canonical) = candidate.canonicalize() {
            if !resolved.contains(&canonical) {
                resolved.push(canonical);
            }
        }
    }
    resolved
}

fn resolve_with_missing_suffix(path: &Path) -> Result<PathBuf> {
    let mut existing = path.to_path_buf();
    let mut suffix = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name().map(|name| name.to_os_string()) else {
            return Err(Error::InvalidSemanticPath(path.to_path_buf()));
        };
        if name == "." || name == ".." {
            return Err(Error::InvalidSemanticPath(path.to_path_buf()));
        }
        suffix.push(name);
        let Some(parent) = existing.parent() else {
            return Err(Error::InvalidSemanticPath(path.to_path_buf()));
        };
        if parent.as_os_str().is_empty() {
            return Err(Error::InvalidSemanticPath(path.to_path_buf()));
        }
        existing = parent.to_path_buf();
    }
    let mut resolved = existing.canonicalize().map_err(Error::Io)?;
    for name in suffix.into_iter().rev() {
        if name == "."
            || name == ".."
            || Path::new(&name)
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(Error::InvalidSemanticPath(path.to_path_buf()));
        }
        resolved.push(name);
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn private_dir_is_owner_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("katok");
        ensure_private_dir(&path).expect("create private dir");
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
    }

    #[test]
    fn shared_system_directory_is_not_chmodded() {
        let path = Path::new("/tmp");
        let before = std::fs::metadata(path).expect("tmp metadata").permissions();
        let result = ensure_private_dir(path);
        let after = std::fs::metadata(path).expect("tmp metadata").permissions();
        if before.mode() != after.mode() {
            std::fs::set_permissions(path, before.clone()).expect("restore /tmp mode");
        }
        assert!(result.is_err(), "shared /tmp must be refused");
        assert_eq!(before.mode(), after.mode());
    }

    #[test]
    fn semantic_dir_must_stay_inside_the_data_directory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = dir.path().join("data");
        ensure_private_dir(&data).expect("data dir");
        let inside = resolve_inside_data_dir(&data, Path::new("custom-semantic")).expect("inside");
        // macOS exposes `/var` as a symlink to `/private/var`, including temp
        // directories, so the resolved path is the canonical one.
        assert_eq!(
            inside,
            data.canonicalize()
                .expect("canonical data dir")
                .join("custom-semantic")
        );

        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).expect("outside");
        assert!(resolve_inside_data_dir(&data, &outside).is_err());
        assert!(resolve_inside_data_dir(&data, Path::new("../outside")).is_err());
        assert!(resolve_inside_data_dir(&data, Path::new(".")).is_err());

        let exports = data.join("exports");
        std::fs::create_dir(&exports).expect("exports");
        std::fs::write(exports.join("transcript.md"), b"keep").expect("marker");
        std::os::unix::fs::symlink(&exports, data.join("semantic")).expect("symlink");
        assert!(resolve_inside_data_dir(&data, Path::new("semantic")).is_err());
        assert_eq!(
            std::fs::read(exports.join("transcript.md")).expect("marker"),
            b"keep"
        );
    }

    #[test]
    fn deletable_child_rejects_a_symlink_that_leaves_the_data_directory() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().expect("tempdir");
        let data = dir.path().join("data");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&data).expect("data");
        std::fs::create_dir_all(&outside).expect("outside");
        std::fs::write(outside.join("marker"), b"keep").expect("marker");
        let link = data.join("semantic");
        symlink(&outside, &link).expect("symlink");

        assert!(ensure_deletable_child(&data, &link).is_err());
        assert!(outside.join("marker").is_file());
    }
}
