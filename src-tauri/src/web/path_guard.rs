use std::path::{Component, Path, PathBuf};

/// Canonicalizes and sandboxes every filesystem path passed from the web frontend
/// (via `/api/fs/*`, `/api/asset`, or `/api/invoke/*`) strictly within configured
/// allowlisted root directories (`--data-dir`, and read-only `--resource-dir`).
#[derive(Clone, Debug)]
pub struct PathGuard {
    data_dir: PathBuf,
    docs_dir: Option<PathBuf>,
    resource_dir: Option<PathBuf>,
    engine_dirs: Vec<PathBuf>,
    read_only: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("Write operation blocked: server is running in --read-only mode")]
    ReadOnly,
    #[error("Path escapes allowed directories: {0}")]
    OutsideSandbox(String),
    #[error("Invalid path: {0}")]
    Invalid(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl PathGuard {
    pub fn new(
        data_dir: PathBuf,
        docs_dir: Option<PathBuf>,
        resource_dir: Option<PathBuf>,
        engine_dirs: Vec<PathBuf>,
        read_only: bool,
    ) -> std::io::Result<Self> {
        if !read_only {
            std::fs::create_dir_all(&data_dir)?;
            if let Some(dir) = &docs_dir {
                std::fs::create_dir_all(dir)?;
            }
        }
        let data_dir = data_dir.canonicalize()?;
        let docs_dir = match docs_dir {
            Some(dir) if dir.exists() => Some(dir.canonicalize()?),
            _ => None,
        };
        let resource_dir = match resource_dir {
            Some(dir) if dir.exists() => Some(dir.canonicalize()?),
            _ => None,
        };
        let mut canon_engine_dirs = Vec::new();
        for dir in engine_dirs {
            if dir.exists() {
                if let Ok(c) = dir.canonicalize() {
                    canon_engine_dirs.push(c);
                }
            }
        }
        Ok(Self {
            data_dir,
            docs_dir,
            resource_dir,
            engine_dirs: canon_engine_dirs,
            read_only,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn docs_dir(&self) -> Option<&Path> {
        self.docs_dir.as_deref()
    }

    pub fn resource_dir(&self) -> Option<&Path> {
        self.resource_dir.as_deref()
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn require_writable(&self) -> Result<(), PathError> {
        if self.read_only {
            Err(PathError::ReadOnly)
        } else {
            Ok(())
        }
    }

    /// Resolve a path that may be relative to `base_dir` (e.g., `AppData` -> `data_dir`).
    pub fn resolve_with_base(&self, raw: &str, base: Option<&str>) -> PathBuf {
        let p = Path::new(raw);
        if p.is_absolute() {
            return p.to_path_buf();
        }
        match base {
            Some("resource") => self
                .resource_dir
                .as_ref()
                .unwrap_or(&self.data_dir)
                .join(p),
            Some("document") => self
                .docs_dir
                .as_ref()
                .map(|d| d.join(p))
                .unwrap_or_else(|| self.data_dir.join("documents").join(p)),
            Some("temp") => self.data_dir.join("tmp").join(p),
            _ => self.data_dir.join(p),
        }
    }

    /// Validate a path for read access (allowed inside `data_dir`, `docs_dir`, or `resource_dir`).
    /// For existing paths, resolves symlinks via `canonicalize()`.
    /// For non-existing paths (e.g., `exists()` check), canonicalizes the nearest
    /// existing ancestor and lexically resolves remaining components without `..`.
    pub fn validate_read(&self, path: &Path) -> Result<PathBuf, PathError> {
        let resolved = self.canonicalize_or_ancestor(path)?;
        if resolved.starts_with(&self.data_dir) {
            return Ok(resolved);
        }
        if let Some(docs_dir) = &self.docs_dir {
            if resolved.starts_with(docs_dir) {
                return Ok(resolved);
            }
        }
        if let Some(res_dir) = &self.resource_dir {
            if resolved.starts_with(res_dir) {
                return Ok(resolved);
            }
        }
        Err(PathError::OutsideSandbox(path.display().to_string()))
    }

    /// Validate an engine executable path (allowed inside `data_dir` or configured `--engine-dir`s).
    pub fn validate_engine(&self, path: &Path) -> Result<PathBuf, PathError> {
        let resolved = self.canonicalize_or_ancestor(path)?;
        if resolved.starts_with(&self.data_dir) {
            return Ok(resolved);
        }
        if self.engine_dirs.iter().any(|dir| resolved.starts_with(dir)) {
            return Ok(resolved);
        }
        Err(PathError::OutsideSandbox(path.display().to_string()))
    }

    /// Validate a path for write access (allowed inside `data_dir` or `docs_dir`, blocked if `--read-only`).
    pub fn validate_write(&self, path: &Path) -> Result<PathBuf, PathError> {
        self.require_writable()?;
        let resolved = self.canonicalize_or_ancestor(path)?;
        if resolved.starts_with(&self.data_dir) {
            return Ok(resolved);
        }
        if let Some(docs_dir) = &self.docs_dir {
            if resolved.starts_with(docs_dir) {
                return Ok(resolved);
            }
        }
        Err(PathError::OutsideSandbox(path.display().to_string()))
    }

    fn canonicalize_or_ancestor(&self, path: &Path) -> Result<PathBuf, PathError> {
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.data_dir.join(path)
        };

        let mut resolved = PathBuf::new();
        for comp in abs.components() {
            match comp {
                Component::Prefix(p) => resolved.push(p.as_os_str()),
                Component::RootDir => resolved.push(comp.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !resolved.pop() {
                        return Err(PathError::OutsideSandbox(path.display().to_string()));
                    }
                }
                Component::Normal(c) => {
                    resolved.push(c);
                    if let Ok(meta) = std::fs::symlink_metadata(&resolved) {
                        if meta.file_type().is_symlink() {
                            // Must resolve existing symlink target; reject dangling symlinks
                            // so writers cannot create files through them outside the sandbox.
                            resolved = resolved.canonicalize().map_err(|_| {
                                PathError::OutsideSandbox(path.display().to_string())
                            })?;
                        } else if meta.is_dir() || meta.is_file() {
                            resolved = resolved.canonicalize()?;
                        }
                    }
                }
            }
        }

        if resolved.as_os_str().is_empty() {
            return Err(PathError::Invalid(path.display().to_string()));
        }
        Ok(resolved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn allows_paths_inside_data_dir_and_rejects_traversal() {
        let data = tempdir().unwrap();
        let res = tempdir().unwrap();
        let outside = tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "nope").unwrap();

        let guard = PathGuard::new(
            data.path().to_path_buf(),
            None,
            Some(res.path().to_path_buf()),
            vec![],
            false,
        )
        .unwrap();

        // New file inside data_dir allowed for read & write
        let target = data.path().join("db/test.duckdb");
        assert!(guard.validate_write(&target).is_ok());
        assert!(guard.validate_read(&target).is_ok());

        // Traversal escaping data_dir blocked
        let escape = data.path().join("../../etc/passwd");
        assert!(guard.validate_read(&escape).is_err());
        assert!(guard.validate_write(&escape).is_err());

        // Resource dir is read-only
        let sound_file = res.path().join("sound/standard/Move.mp3");
        assert!(guard.validate_read(&sound_file).is_ok());
        assert!(guard.validate_write(&sound_file).is_err());

        // Symlink inside data_dir pointing outside is blocked
        #[cfg(unix)]
        {
            let link = data.path().join("evil_link");
            std::os::unix::fs::symlink(outside.path().join("secret.txt"), &link).unwrap();
            assert!(guard.validate_read(&link).is_err());
            assert!(guard.validate_write(&link).is_err());
        }
    }

    #[test]
    fn read_only_mode_blocks_all_writes() {
        let data = tempdir().unwrap();
        let guard = PathGuard::new(data.path().to_path_buf(), None, None, vec![], true).unwrap();
        assert!(guard.validate_read(&data.path().join("a.pgn")).is_ok());
        assert!(matches!(
            guard.validate_write(&data.path().join("a.pgn")),
            Err(PathError::ReadOnly)
        ));
    }

    #[test]
    fn docs_dir_allows_read_and_write_within_docs_root() {
        let data = tempdir().unwrap();
        let docs = tempdir().unwrap();
        let guard = PathGuard::new(
            data.path().to_path_buf(),
            Some(docs.path().to_path_buf()),
            None,
            vec![],
            false,
        )
        .unwrap();
        assert!(guard.validate_write(&docs.path().join("repertoire.pgn")).is_ok());
        assert!(guard.validate_read(&docs.path().join("repertoire.pgn")).is_ok());
        assert!(guard.validate_write(&docs.path().join("../escape.pgn")).is_err());
    }
}
