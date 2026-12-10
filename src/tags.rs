//! Tags: comments such as `// spec: login.R2` that link a test to a requirement.

use crate::spec::is_requirement_id;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tag {
    pub spec: String,
    pub requirement: String,
    /// Relative to the project root, with `/` separators.
    pub file: String,
    /// The line of the `spec:` comment.
    pub tag_line: usize,
    /// The line handed to the test runner: the tag's own line when code comes before the
    /// comment, otherwise the next line that is not blank, a comment, an attribute or a
    /// decorator.
    pub test_line: usize,
    /// The test's name as read from that line, when it could be read.
    pub test_name: Option<String>,
}

/// Comment openers a tag may follow.
const COMMENT_MARKERS: [&str; 4] = ["//", "#", "--", "*"];
const MAX_FILE_BYTES: u64 = 1 << 20;

/// Every tag in the project's source files. Files ignored by git, hidden files, `target`,
/// `node_modules`, `vendor`, markdown and the `specs/` folder are skipped.
pub fn scan(root: &Path) -> Vec<Tag> {
    let mut tags = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.depth() > 0
                && e.file_type().is_some_and(|t| t.is_dir())
                && matches!(
                    name.as_ref(),
                    "target" | "node_modules" | "vendor" | "specs"
                ))
        })
        .build();
    for entry in walker.flatten() {
        let path = entry.path();
        if !entry.file_type().is_some_and(|t| t.is_file())
            || path.extension().is_some_and(|e| e == "md")
            || entry.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE_BYTES
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        if !text.contains("spec:") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        tags.extend(scan_text(&rel, &text));
    }
    tags.sort_by(|a, b| (&a.file, a.tag_line).cmp(&(&b.file, b.tag_line)));
    tags
}

pub fn scan_text(file: &str, text: &str) -> Vec<Tag> {
    let lines: Vec<&str> = text.lines().collect();
    let mut tags = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(at) = line.find("spec:") else {
            continue;
        };
        let before = line[..at].trim_end();
        let Some(code) = COMMENT_MARKERS.iter().find_map(|m| {
            before
                .strip_suffix(m)
                .map(|code| code.trim_end_matches('/'))
        }) else {
            continue;
        };
        // An open quote before the comment marker means the tag is inside a string.
        if code.matches('"').count() % 2 == 1 || code.matches('`').count() % 2 == 1 {
            continue;
        }
        let ids = parse_ids(&line[at + "spec:".len()..]);
        if ids.is_empty() {
            continue;
        }
        // A comment-only line (`//`, `///`, `/*`, `*`, `#`) leaves no code before the tag.
        let test_line = if code.trim().is_empty() {
            next_code_line(&lines, i + 1).unwrap_or(i) + 1
        } else {
            i + 1
        };
        let test_name = lines.get(test_line - 1).and_then(|l| test_name(l));
        for (spec, requirement) in ids {
            tags.push(Tag {
                spec,
                requirement,
                file: file.to_string(),
                tag_line: i + 1,
                test_line,
                test_name: test_name.clone(),
            });
        }
    }
    tags
}

/// `login.R2, auth/login.R3 */` gives `[("login","R2"), ("auth/login","R3")]`.
fn parse_ids(rest: &str) -> Vec<(String, String)> {
    rest.split([',', ' ', '\t'])
        .take_while(|t| *t != "*/" && *t != "-->")
        .filter_map(|t| {
            let (spec, req) = t.trim().rsplit_once('.')?;
            (!spec.is_empty() && is_requirement_id(req))
                .then(|| (spec.to_string(), req.to_string()))
        })
        .collect()
}

fn next_code_line(lines: &[&str], from: usize) -> Option<usize> {
    (from..lines.len()).find(|&j| {
        let t = lines[j].trim();
        !(t.is_empty()
            || ["//", "/*", "*", "#", "--", "@"]
                .iter()
                .any(|p| t.starts_with(p)))
    })
}

/// The test's name from its first line: `fn name`, `func Name`, `def name`, or the string in
/// `it("name"`, `test("name"`.
pub fn test_name(line: &str) -> Option<String> {
    let t = line.trim();
    // A Bend law: `law limit_zero:`.
    if let Some(rest) = t.strip_prefix("law ") {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        return (!name.is_empty()).then_some(name);
    }
    for key in ["fn ", "func ", "def "] {
        if let Some(at) = t.find(key) {
            let rest = &t[at + key.len()..];
            // Go methods: `func (s *Suite) TestX(`.
            let rest = if rest.starts_with('(') {
                rest.split_once(')').map_or(rest, |(_, r)| r.trim_start())
            } else {
                rest
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    for key in ["it(", "test(", "it.only(", "test.only("] {
        if let Some(at) = t.find(key) {
            let rest = &t[at + key.len()..];
            let quote = rest
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\'' | '`'))?;
            let body = &rest[1..];
            return body.find(quote).map(|end| body[..end].to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: tags.R1
    #[test]
    fn a_tag_above_a_test_points_at_the_test() {
        let text = "\n// spec: login.R2\n#[test]\nfn locks_after_five() {\n}\n";
        let tags = scan_text("src/a.rs", text);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].spec, "login");
        assert_eq!(tags[0].requirement, "R2");
        assert_eq!(tags[0].tag_line, 2);
        assert_eq!(tags[0].test_line, 4);
        assert_eq!(tags[0].test_name.as_deref(), Some("locks_after_five"));
    }

    // spec: tags.R2
    #[test]
    fn one_tag_can_name_several_requirements() {
        let tags = scan_text("t.py", "# spec: login.R1, auth/session.R3\ndef test_x():\n");
        let ids: Vec<_> = tags
            .iter()
            .map(|t| format!("{}.{}", t.spec, t.requirement))
            .collect();
        assert_eq!(ids, ["login.R1", "auth/session.R3"]);
        assert_eq!(tags[0].test_line, 2);
        assert_eq!(tags[0].test_name.as_deref(), Some("test_x"));
    }

    // spec: tags.R3
    #[test]
    fn a_tag_after_code_points_at_its_own_line() {
        let tags = scan_text(
            "a_test.go",
            "func TestLock(t *testing.T) { // spec: login.R2\n",
        );
        assert_eq!(tags[0].test_line, 1);
        assert_eq!(tags[0].test_name.as_deref(), Some("TestLock"));
    }

    // spec: tags.R4
    #[test]
    fn text_that_is_not_a_comment_is_not_a_tag() {
        let text = "let s = \"spec: login.R1\";\nlet t = \"// spec: login.R1\";\n// spec: nothing here\n// spec: login.X1\n";
        assert!(scan_text("a.rs", text).is_empty());
    }

    // spec: format.R-004
    #[test]
    fn a_tag_names_new_ids_like_old_ones() {
        let tags = scan_text(
            "a_test.go",
            "// spec: login.R-001\nfunc TestA() {}\n// spec: login.AC-001, login.AC-002\nfunc TestB() {}\n",
        );
        let ids: Vec<_> = tags
            .iter()
            .map(|t| format!("{}.{} {}", t.spec, t.requirement, t.test_line))
            .collect();
        assert_eq!(ids, ["login.R-001 2", "login.AC-001 4", "login.AC-002 4"]);
    }

    #[test]
    fn reads_test_names() {
        assert_eq!(
            test_name("func (s *Suite) TestA(t)").as_deref(),
            Some("TestA")
        );
        assert_eq!(
            test_name("  it('locks the account', () => {").as_deref(),
            Some("locks the account")
        );
        assert_eq!(test_name("async def test_b():").as_deref(), Some("test_b"));
        assert_eq!(test_name("const x = 1"), None);
    }

    #[test]
    fn block_comments_work() {
        let tags = scan_text("a.ts", "/* spec: login.R1 */\ntest(\"x\", () => {})\n");
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].test_line, 2);
        assert_eq!(tags[0].test_name.as_deref(), Some("x"));
    }

    #[test]
    fn scan_skips_specs_and_ignored_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        std::fs::write(root.join("src/a.rs"), "// spec: a.R1\nfn t() {}\n").unwrap();
        std::fs::write(root.join("node_modules/x/b.js"), "// spec: a.R1\n").unwrap();
        std::fs::write(root.join("specs/a.md"), "- R1: x // spec: a.R1\n").unwrap();
        let tags = scan(root);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].file, "src/a.rs");
    }
}
