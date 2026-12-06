//! A record of the project's files (size and modification time) taken when a session starts.
//!
//! At Stop the files are listed again. A file that is new, gone or different was changed
//! during the session, by any tool: the Edit tool, a shell command or a script.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Relative path (with `/` separators) to `[size, modified time in nanoseconds]`.
pub type Snapshot = BTreeMap<String, [u64; 2]>;

/// Every file in the project, except ignored and hidden files and the `target`,
/// `node_modules` and `vendor` folders. Only metadata is read, so it is quick.
pub fn take(root: &Path) -> Snapshot {
    let walker = ignore::WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|e| {
            !(e.depth() > 0
                && e.file_type().is_some_and(|t| t.is_dir())
                && matches!(
                    e.file_name().to_string_lossy().as_ref(),
                    "target" | "node_modules" | "vendor"
                ))
        })
        .build();
    let mut files = Snapshot::new();
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        files.insert(rel, [meta.len(), modified]);
    }
    files
}

/// The files that are new, gone or different in `after`.
pub fn changed(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut out: Vec<String> = after
        .iter()
        .filter(|(path, stat)| before.get(*path) != Some(stat))
        .map(|(path, _)| path.clone())
        .collect();
    out.extend(before.keys().filter(|p| !after.contains_key(*p)).cloned());
    out.sort();
    out
}

pub fn load(path: &Path) -> Option<Snapshot> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

pub fn save(path: &Path, snapshot: &Snapshot) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(snapshot) {
        let _ = std::fs::write(path, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_new_gone_and_changed_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("keep.go"), "a").unwrap();
        std::fs::write(root.join("edit.go"), "a").unwrap();
        std::fs::write(root.join("gone.go"), "a").unwrap();
        let before = take(root);

        std::fs::write(root.join("edit.go"), "ab").unwrap();
        std::fs::remove_file(root.join("gone.go")).unwrap();
        std::fs::write(root.join("new.go"), "a").unwrap();
        let after = take(root);

        assert_eq!(changed(&before, &after), ["edit.go", "gone.go", "new.go"]);
        let file = root.join("state/s.json");
        save(&file, &before);
        assert_eq!(load(&file), Some(before));
    }
}
