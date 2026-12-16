//! Tests that passed earlier in a session, so a Stop with nothing new to check answers at once.
//!
//! A pass is kept under a key: a hash of the test file's content and of the content of every
//! file changed during the session. The session snapshot shows that every other file is as it
//! was when the session started, so while that key stays the same the test would pass again,
//! and it is not run. Only passes are kept: a failing test always runs again.
//!
//! The cache belongs to one session (`<session>.passes.json`, next to its snapshot) because
//! the key leans on that session's snapshot. Between sessions files may change that the key
//! does not cover.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct PassCache {
    path: PathBuf,
    /// The hash of the changed files and their content.
    changed: u128,
    /// `file:line` to the key the test passed under.
    passes: Mutex<BTreeMap<String, String>>,
    /// Each test file's key, worked out once.
    keys: Mutex<BTreeMap<String, String>>,
}

impl PassCache {
    /// The cache saved at `path`, for a session in which the files `changed` (relative to
    /// `root`) changed.
    pub fn load(path: PathBuf, root: &Path, changed: &[String]) -> Self {
        let mut hash = Fnv::new();
        for file in changed {
            hash.field(file.as_bytes());
            match std::fs::read(root.join(file)) {
                Ok(bytes) => hash.field(&bytes),
                // A deleted file: its absence is part of the key.
                Err(_) => hash.field(b"\0gone"),
            }
        }
        let passes = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        PassCache {
            path,
            changed: hash.0,
            passes: Mutex::new(passes),
            keys: Mutex::new(BTreeMap::new()),
        }
    }

    fn key(&self, root: &Path, file: &str) -> String {
        let mut keys = self.keys.lock().unwrap();
        keys.entry(file.to_string())
            .or_insert_with(|| {
                let mut hash = Fnv(self.changed);
                hash.field(file.as_bytes());
                hash.field(&std::fs::read(root.join(file)).unwrap_or_default());
                format!("{:032x}", hash.0)
            })
            .clone()
    }

    /// The test at `file:line` passed under the key it has now.
    pub fn passed(&self, root: &Path, file: &str, line: usize) -> bool {
        let key = self.key(root, file);
        self.passes.lock().unwrap().get(&format!("{file}:{line}")) == Some(&key)
    }

    /// Remembers that the test at `file:line` passed.
    pub fn record(&self, root: &Path, file: &str, line: usize) {
        let key = self.key(root, file);
        self.passes
            .lock()
            .unwrap()
            .insert(format!("{file}:{line}"), key);
    }

    pub fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&*self.passes.lock().unwrap()) {
            let _ = std::fs::write(&self.path, text);
        }
    }
}

/// FNV-1a, 128 bits: the same on every build and machine, and no dependency.
struct Fnv(u128);

impl Fnv {
    fn new() -> Self {
        Fnv(0x6c62272e07bb014262b821756295c58d)
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u128::from(*b);
            self.0 = self.0.wrapping_mul(0x0000000001000000000000000000013b);
        }
    }

    /// Bytes with their length first, so two fields never read as one.
    fn field(&mut self, bytes: &[u8]) {
        self.write(&(bytes.len() as u64).to_le_bytes());
        self.write(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_holds_until_the_test_file_or_a_changed_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a_test.go"), "test").unwrap();
        std::fs::write(root.join("a.go"), "one").unwrap();
        let path = root.join("state/s.passes.json");
        let changed = ["a.go".to_string()];

        let cache = PassCache::load(path.clone(), root, &changed);
        assert!(!cache.passed(root, "a_test.go", 3));
        cache.record(root, "a_test.go", 3);
        cache.save();
        let cache = PassCache::load(path.clone(), root, &changed);
        assert!(cache.passed(root, "a_test.go", 3));
        assert!(!cache.passed(root, "a_test.go", 9));

        std::fs::write(root.join("a.go"), "two").unwrap();
        assert!(!PassCache::load(path.clone(), root, &changed).passed(root, "a_test.go", 3));
        std::fs::write(root.join("a.go"), "one").unwrap();
        std::fs::write(root.join("a_test.go"), "test 2").unwrap();
        assert!(!PassCache::load(path.clone(), root, &changed).passed(root, "a_test.go", 3));
        // Another file changing in the session also starts over.
        std::fs::write(root.join("a_test.go"), "test").unwrap();
        let more = ["a.go".to_string(), "b.go".to_string()];
        assert!(!PassCache::load(path, root, &more).passed(root, "a_test.go", 3));
    }
}
