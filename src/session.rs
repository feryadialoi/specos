//! Which specs the agent touched in this session, read from the Claude Code transcript.
//!
//! A spec is touched when the agent read or changed its file, asked for it through the
//! MCP tools or through `specos check` / `specos show` in Bash, or changed a file in a
//! folder that holds a test tagged with it and using that file. Files changed on disk in
//! other ways (a shell command, a script) are found by comparing snapshots; see
//! [`changed_files_specs`].

use crate::spec::{Spec, normalize_id};
use crate::tags::Tag;
use crate::uses::uses_file;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

pub fn touched_specs(
    transcript: &str,
    root: &Path,
    specs: &[Spec],
    tags: &[Tag],
) -> BTreeSet<String> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut touched = BTreeSet::new();
    for line in transcript.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if entry["type"] != "assistant" {
            continue;
        }
        let Some(content) = entry["message"]["content"].as_array() else {
            continue;
        };
        for item in content.iter().filter(|i| i["type"] == "tool_use") {
            let name = item["name"].as_str().unwrap_or("");
            let input = &item["input"];
            if name.starts_with("mcp__")
                && (name.ends_with("spec_read") || name.ends_with("spec_status"))
            {
                if let Some(id) = input["spec"].as_str() {
                    touched.insert(normalize_id(id));
                }
                continue;
            }
            if name == "Bash" {
                if let Some(cmd) = input["command"].as_str() {
                    touched.extend(specos_command_specs(cmd, specs));
                }
                continue;
            }
            let Some(path) = input["file_path"]
                .as_str()
                .or_else(|| input["notebook_path"].as_str())
            else {
                continue;
            };
            let Some(rel) = relative(&root, path) else {
                continue;
            };
            file_specs(
                &rel,
                EDIT_TOOLS.contains(&name),
                &root,
                specs,
                tags,
                &mut touched,
            );
        }
    }
    touched.retain(|id| specs.iter().any(|s| &s.id == id));
    touched
}

/// The specs touched by files changed on disk during the session, however they were
/// changed: a changed spec file touches its spec, and any other changed file touches the
/// specs tagged in its folder by tests that use it.
pub fn changed_files_specs(
    files: &[String],
    root: &Path,
    specs: &[Spec],
    tags: &[Tag],
) -> BTreeSet<String> {
    let mut touched = BTreeSet::new();
    for rel in files {
        file_specs(rel, true, root, specs, tags, &mut touched);
    }
    touched
}

/// Adds the specs that the file `rel` touches: its own spec when it is a spec file, and,
/// when it was changed, the specs tagged by tests in its folder whose file uses it (see
/// [`uses_file`]).
fn file_specs(
    rel: &str,
    changed: bool,
    root: &Path,
    specs: &[Spec],
    tags: &[Tag],
    touched: &mut BTreeSet<String>,
) {
    if let Some(spec) = specs.iter().find(|s| s.path == rel) {
        touched.insert(spec.id.clone());
    }
    if changed {
        let dir = folder(rel);
        // Each test file is read once.
        let mut used: BTreeMap<&str, bool> = BTreeMap::new();
        for tag in tags.iter().filter(|t| folder(&t.file) == dir) {
            if *used
                .entry(&tag.file)
                .or_insert_with(|| uses_file(root, &tag.file, rel))
            {
                touched.insert(tag.spec.clone());
            }
        }
    }
}

/// The folder part of a relative path with `/` separators; `""` for the project root.
fn folder(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The specs named by `specos check` or `specos show` in a shell command. `specos check`
/// with no names checks every spec, so it touches them all.
fn specos_command_specs(cmd: &str, specs: &[Spec]) -> Vec<String> {
    let mut found = Vec::new();
    for part in cmd.split(['\n', ';', '|', '&']) {
        let words: Vec<&str> = part.split_whitespace().collect();
        let Some(at) = words
            .iter()
            .position(|w| *w == "specos" || w.ends_with("/specos"))
        else {
            continue;
        };
        let sub = words.get(at + 1).copied().unwrap_or("");
        if sub != "check" && sub != "show" {
            continue;
        }
        let names: Vec<String> = words[at + 2..]
            .iter()
            .take_while(|w| !w.starts_with(['>', '<', '2']))
            .filter(|w| !w.starts_with('-'))
            .map(|w| normalize_id(w))
            .collect();
        if names.is_empty() && sub == "check" {
            found.extend(specs.iter().map(|s| s.id.clone()));
        } else {
            found.extend(names);
        }
    }
    found
}

fn relative(root: &Path, path: &str) -> Option<String> {
    let p = Path::new(path);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    // The file may be gone (deleted); fall back to the path as written.
    let abs = abs.canonicalize().unwrap_or(abs);
    let rel = abs.strip_prefix(root).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::parse;
    use crate::tags::scan_text;

    fn tool(name: &str, input: Value) -> String {
        serde_json::json!({
            "type": "assistant",
            "message": {"content": [{"type": "tool_use", "name": name, "input": input}]}
        })
        .to_string()
    }

    // spec: hooks.R6
    #[test]
    fn specos_check_or_show_in_bash_touches_the_named_specs() {
        let specs = vec![
            parse("login", "specs/login.md", "- R1: a\n"),
            parse("billing", "specs/billing.md", "- R1: a\n"),
        ];
        let got = |cmd: &str| {
            let t = tool("Bash", serde_json::json!({"command": cmd}));
            touched_specs(&t, Path::new("/nonexistent"), &specs, &[])
                .into_iter()
                .collect::<Vec<_>>()
        };
        assert_eq!(
            got("go test ./... 2>&1 | tail; specos check login 2>&1 | tail"),
            ["login"]
        );
        assert_eq!(got("specos show specs/billing.md --json"), ["billing"]);
        assert_eq!(got("specos check"), ["billing", "login"]);
        assert!(got("specos list && echo specos").is_empty());
    }

    // spec: hooks.R7
    #[test]
    fn changing_a_file_next_to_a_tagged_test_touches_its_spec() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("api")).unwrap();
        let specs = vec![parse("login", "specs/login.md", "- R1: a\n")];
        let tags = scan_text("api/login_test.go", "// spec: login.R1\nfunc TestA() {}\n");
        let edit = |p: &str| {
            let t = tool("Write", serde_json::json!({"file_path": root.join(p)}));
            touched_specs(&t, &root, &specs, &tags).len()
        };
        assert_eq!(edit("api/login.go"), 1);
        assert_eq!(edit("main.go"), 0);
        assert_eq!(edit("api/sub/x.go"), 0);
    }

    // spec: hooks.R9
    #[test]
    fn a_changed_file_touches_only_the_specs_whose_test_file_uses_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let files = [
            (
                "src/problems.rs",
                "use crate::lsp::Client;\n// spec: problems.R1\nfn a() {}\n",
            ),
            (
                "src/graph.rs",
                "use crate::files;\n// spec: graph.R1\nfn b() {}\n",
            ),
            (
                "src/ui.test.ts",
                "import { x } from './lsp';\n// spec: ui.R1\ntest('c', () => {});\n",
            ),
        ];
        let mut tags = Vec::new();
        for (path, text) in files {
            std::fs::write(root.join(path), text).unwrap();
            tags.extend(scan_text(path, text));
        }
        let specs: Vec<Spec> = ["problems", "graph", "ui"]
            .iter()
            .map(|id| parse(id, &format!("specs/{id}.md"), "- R1: a\n"))
            .collect();
        let touched = |changed: &str| {
            changed_files_specs(&[changed.to_string()], &root, &specs, &tags)
                .into_iter()
                .collect::<Vec<_>>()
        };
        // Only problems.rs uses the Rust module; the TypeScript test is another language.
        assert_eq!(touched("src/lsp.rs"), ["problems", "ui"]);
        // The test file itself, and the TypeScript file it imports.
        assert_eq!(touched("src/graph.rs"), ["graph", "ui"]);
        assert_eq!(touched("src/lsp.ts"), ["graph", "problems", "ui"]);
        assert_eq!(touched("src/other.ts"), ["graph", "problems"]);
        // A crate root, and a file in no known language, keep the whole folder.
        assert_eq!(touched("src/main.rs"), ["graph", "problems", "ui"]);
        assert_eq!(touched("src/config.toml"), ["graph", "problems", "ui"]);
    }

    // spec: hooks.R3
    #[test]
    fn finds_specs_read_changed_or_reached_through_their_tests() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        std::fs::write(root.join("specs/login.md"), "- R1: a\n").unwrap();
        std::fs::write(
            root.join("a_test.go"),
            "// spec: billing.R1\nfunc TestA() {}\n",
        )
        .unwrap();
        let specs = vec![
            parse("login", "specs/login.md", "- R1: a\n"),
            parse("billing", "specs/billing.md", "- R1: a\n"),
            parse("search", "specs/search.md", "- R1: a\n"),
            parse("audit", "specs/audit.md", "- R1: a\n"),
        ];
        let mut tags = scan_text("a_test.go", "// spec: billing.R1\nfunc TestA() {}\n");
        std::fs::create_dir_all(root.join("other")).unwrap();
        std::fs::write(
            root.join("other/b_test.go"),
            "// spec: search.R1\nfunc TestB() {}\n",
        )
        .unwrap();
        tags.extend(scan_text(
            "other/b_test.go",
            "// spec: search.R1\nfunc TestB() {}\n",
        ));
        let transcript = [
            tool(
                "Read",
                serde_json::json!({"file_path": root.join("specs/login.md")}),
            ),
            tool(
                "Edit",
                serde_json::json!({"file_path": root.join("a_test.go")}),
            ),
            // Reading a tagged test is not a change: search stays untouched.
            tool(
                "Read",
                serde_json::json!({"file_path": root.join("other/b_test.go")}),
            ),
            tool(
                "mcp__plugin_specos_specos__spec_status",
                serde_json::json!({"spec": "specs/audit.md"}),
            ),
            "not json".to_string(),
        ]
        .join("\n");
        let got = touched_specs(&transcript, &root, &specs, &tags);
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            ["audit", "billing", "login"]
        );
    }
}
