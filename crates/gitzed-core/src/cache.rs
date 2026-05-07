use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::PathBuf,
};

use crate::{GitzedError, Result};

#[derive(Clone, Debug)]
pub struct GitCache {
    dir: PathBuf,
}

impl GitCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn is_cacheable(&self, args: &[&str]) -> bool {
        matches!(
            args.first().copied(),
            Some("blame" | "log" | "show" | "shortlog")
        )
    }

    pub fn get_or_insert(
        &self,
        repo_root: &PathBuf,
        head: &str,
        args: &[&str],
        load: impl FnOnce() -> Result<String>,
    ) -> Result<String> {
        fs::create_dir_all(&self.dir)?;
        let key = cache_key(repo_root, head, args);
        let path = self.dir.join(format!("{key:016x}.txt"));
        match fs::read_to_string(&path) {
            Ok(value) => return Ok(value),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(GitzedError::Io(error)),
        }

        let value = load()?;
        fs::write(path, &value)?;
        Ok(value)
    }
}

fn cache_key(repo_root: &PathBuf, head: &str, args: &[&str]) -> u64 {
    let mut hasher = DefaultHasher::new();
    repo_root.hash(&mut hasher);
    head.hash(&mut hasher);
    for arg in args {
        arg.hash(&mut hasher);
    }
    hasher.finish()
}
