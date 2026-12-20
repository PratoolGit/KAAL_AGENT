use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::error::{KaalError, Result};

/// All filesystem locations KAAL owns. Everything the agent can read or write
/// is confined to `data_dir` unless the user grants a broader permission.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let dirs = ProjectDirs::from("com", "KAAL", "KAAL").ok_or_else(|| {
            KaalError::Config("no home directory available for application data".into())
        })?;
        Ok(Self {
            data_dir: dirs.data_dir().to_path_buf(),
            config_dir: dirs.config_dir().to_path_buf(),
            cache_dir: dirs.cache_dir().to_path_buf(),
        })
    }

    pub fn at(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        Self {
            config_dir: data_dir.join("config"),
            cache_dir: data_dir.join("cache"),
            data_dir,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [&self.data_dir, &self.config_dir, &self.cache_dir] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("kaal.db")
    }

    pub fn attachments_dir(&self) -> PathBuf {
        self.data_dir.join("attachments")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn workspace_dir(&self) -> PathBuf {
        self.data_dir.join("workspace")
    }

    pub fn screenshots_dir(&self) -> PathBuf {
        self.data_dir.join("screenshots")
    }

    pub fn ensure_runtime_dirs(&self) -> Result<()> {
        self.ensure()?;
        for dir in [
            self.attachments_dir(),
            self.logs_dir(),
            self.workspace_dir(),
            self.screenshots_dir(),
        ] {
            std::fs::create_dir_all(&dir)?;
        }
        Ok(())
    }

    /// Normalize `candidate` and confirm it lives under `root`.
    pub fn confine(&self, root: &Path, candidate: &Path) -> Result<PathBuf> {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let joined = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            root.join(candidate)
        };
        let normalized = normalize_lexically(&joined);
        if !normalized.starts_with(&root) {
            return Err(KaalError::PermissionDenied(format!(
                "path escapes the KAAL sandbox: {}",
                candidate.display()
            )));
        }
        Ok(normalized)
    }
}

/// Resolve `..` and `.` without touching the filesystem (so it works for
/// paths that do not exist yet).
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        use std::path::Component;
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confinement_blocks_traversal() {
        let paths = AppPaths::at("/tmp/kaal-test");
        let root = std::path::Path::new("/tmp/kaal-test/workspace");
        assert!(paths.confine(root, Path::new("notes.txt")).is_ok());
        assert!(paths.confine(root, Path::new("../../etc/passwd")).is_err());
        assert!(paths.confine(root, Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn lexical_normalization() {
        assert_eq!(
            normalize_lexically(Path::new("/a/b/../c/./d")),
            PathBuf::from("/a/c/d")
        );
    }

    #[test]
    fn runtime_directories_are_created() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::at(dir.path());
        paths.ensure_runtime_dirs().unwrap();
        assert!(paths.attachments_dir().is_dir());
        assert!(paths.logs_dir().is_dir());
        assert!(paths.workspace_dir().is_dir());
    }
}
