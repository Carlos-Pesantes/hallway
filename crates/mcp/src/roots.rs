//! The automation roots: the only folders the MCP server reads from or writes to.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Roots {
    read: PathBuf,
    write: PathBuf,
}

impl Roots {
    /// Both folders must exist.
    ///
    /// # Errors
    /// When either is missing or not a folder.
    pub fn new(read: &Path, write: &Path) -> Result<Self, String> {
        let canon = |p: &Path, what: &str| -> Result<PathBuf, String> {
            let c = p.canonicalize().map_err(|e| format!("{what} {}: {e}", p.display()))?;
            if c.is_dir() { Ok(c) } else { Err(format!("{what} {} is not a folder", p.display())) }
        };
        Ok(Self { read: canon(read, "automation read root")?, write: canon(write, "automation write root")? })
    }

    /// `path` (relative paths are taken inside the root) if it is inside the read root.
    ///
    /// # Errors
    /// When it is outside, or does not exist.
    pub fn readable(&self, path: &str) -> Result<PathBuf, String> {
        let p = self.read.join(path);
        let c = p.canonicalize().map_err(|e| format!("{path}: {e}"))?;
        if c.starts_with(&self.read) { Ok(c) } else { Err(format!("{path} is outside the automation read root {}", self.read.display())) }
    }

    /// `path` (relative paths are taken inside the root) if it would be inside the write root.
    ///
    /// # Errors
    /// When its folder is outside the root or does not exist.
    pub fn writable(&self, path: &str) -> Result<PathBuf, String> {
        let p = self.write.join(path);
        let name = p.file_name().ok_or_else(|| format!("{path} names no file"))?.to_owned();
        let dir = p.parent().ok_or_else(|| format!("{path} has no folder"))?;
        let dir = dir.canonicalize().map_err(|e| format!("{path}: {e}"))?;
        let target = dir.join(name);
        // A link inside the root could point anywhere: never write through one.
        if std::fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{path} is a symbolic link; write to a plain file inside the root"));
        }
        if dir.starts_with(&self.write) { Ok(target) } else { Err(format!("{path} is outside the automation write root {}", self.write.display())) }
    }
}
