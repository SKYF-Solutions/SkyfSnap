//! Collision-safe filesystem storage adapter implementing `StoragePort`.

use std::fs;
use std::path::{Path, PathBuf};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::StoragePort;

#[derive(Default)]
pub struct FsStorageAdapter;

impl FsStorageAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl StoragePort for FsStorageAdapter {
    fn save_unique(&self, dir: &Path, filename: &str, bytes: &[u8]) -> AppResult<PathBuf> {
        let target = self.reserve_unique_path(dir, filename)?;
        fs::write(&target, bytes).map_err(|e| {
            ApplicationError::Storage(format!("failed to write file '{}': {e}", target.display()))
        })?;
        Ok(target)
    }

    fn reserve_unique_path(&self, dir: &Path, filename: &str) -> AppResult<PathBuf> {
        fs::create_dir_all(dir).map_err(|e| {
            ApplicationError::Storage(format!(
                "failed to create directory '{}': {e}",
                dir.display()
            ))
        })?;
        Ok(resolve_unique_path(dir, filename))
    }
}

fn resolve_unique_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("skyfSnap");
    let ext = path.extension().and_then(|s| s.to_str());

    for index in 1..10_000u32 {
        let next_name = match ext {
            Some(e) => format!("{stem}_{index}.{e}"),
            None => format!("{stem}_{index}"),
        };
        let next_path = dir.join(next_name);
        if !next_path.exists() {
            return next_path;
        }
    }

    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_without_overwriting_existing_file() {
        let dir = std::env::temp_dir().join(format!("skyfsnap_store_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let store = FsStorageAdapter::new();
        let p1 = store.save_unique(&dir, "shot.png", b"first").expect("p1");
        let p2 = store.save_unique(&dir, "shot.png", b"second").expect("p2");

        assert_ne!(p1, p2);
        assert_eq!(p1.file_name().and_then(|s| s.to_str()), Some("shot.png"));
        assert_eq!(p2.file_name().and_then(|s| s.to_str()), Some("shot_1.png"));
        assert_eq!(fs::read(&p1).expect("read1"), b"first");
        assert_eq!(fs::read(&p2).expect("read2"), b"second");

        let _ = fs::remove_dir_all(&dir);
    }
}
