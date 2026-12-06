//! Which specs the agent touched in this session, read from the Claude Code transcript.
//!
//! A spec is touched when the agent read or changed its file, asked for it through the
//! MCP tools, or changed a file that holds one of its tags.

use crate::spec::{Spec, normalize_id};
use crate::tags::Tag;
use serde_json::Value;
use std::collections::BTreeSet;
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
            let Some(path) = input["file_path"]
                .as_str()
                .or_else(|| input["notebook_path"].as_str())
            else {
                continue;
            };
            let Some(rel) = relative(&root, path) else {
                continue;
            };
            if let Some(spec) = specs.iter().find(|s| s.path == rel) {
                touched.insert(spec.id.clone());
            }
            if EDIT_TOOLS.contains(&name) {
                touched.extend(
                    tags.iter()
                        .filter(|t| t.file == rel)
                        .map(|t| t.spec.clone()),
                );
            }
        }
    }
    touched.retain(|id| specs.iter().any(|s| &s.id == id));
    touched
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
        std::fs::write(
            root.join("b_test.go"),
            "// spec: search.R1\nfunc TestB() {}\n",
        )
        .unwrap();
        tags.extend(scan_text(
            "b_test.go",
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
                serde_json::json!({"file_path": root.join("b_test.go")}),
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
