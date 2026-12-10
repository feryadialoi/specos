//! `specos migrate`: rewrite old ids (`R3`, `S1`, `F1`, `I1`, `A1`) to new ones with the same
//! number (`R-003`, `ST-001`, `FL-001`, `IN-001`, `API-001`) in the spec, in every tag naming
//! them, and in LAWS.bend tags.

use crate::spec::Spec;
use crate::tags::Tag;
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::Path;

/// One rewrite on one line of one file.
#[derive(Debug, Clone, PartialEq)]
pub struct Rewrite {
    pub file: String,
    pub line: usize,
    pub before: String,
    pub after: String,
}

/// The new id for an old one: `R3` gives `R-003`, `A12` gives `API-012`. None for an id that
/// is already new.
pub fn new_id(old: &str) -> Option<String> {
    if old.contains('-') {
        return None;
    }
    let mut chars = old.chars();
    let prefix = match chars.next()? {
        'R' => "R",
        'S' => "ST",
        'F' => "FL",
        'I' => "IN",
        'A' => "API",
        _ => return None,
    };
    let digits = chars.as_str();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{prefix}-{digits:0>3}"))
}

/// The rewrites that move `specs` to new ids, the spec files first, then each tag.
pub fn plan(specs: &[Spec], tags: &[Tag]) -> Result<Vec<Rewrite>> {
    let mut out = Vec::new();
    for spec in specs {
        let renames: BTreeMap<&str, String> = spec
            .requirements
            .iter()
            .filter_map(|r| new_id(&r.id).map(|n| (r.id.as_str(), n)))
            .collect();
        for (old, new) in &renames {
            if spec.requirement(new).is_some() {
                bail!(
                    "{}: {old} would become {new}, which the spec already has",
                    spec.path
                );
            }
        }
        for r in &spec.requirements {
            if let Some(new) = renames.get(r.id.as_str()) {
                out.push(Rewrite {
                    file: spec.path.clone(),
                    line: r.line,
                    before: r.id.clone(),
                    after: new.clone(),
                });
            }
        }
        for t in tags.iter().filter(|t| t.spec == spec.id) {
            if let Some(new) = renames.get(t.requirement.as_str()) {
                out.push(Rewrite {
                    file: t.file.clone(),
                    line: t.tag_line,
                    before: format!("{}.{}", t.spec, t.requirement),
                    after: format!("{}.{new}", t.spec),
                });
            }
        }
    }
    Ok(out)
}

/// Where `needle` stands on its own in `line`: not inside a longer id or name.
fn find_token(line: &str, needle: &str) -> Option<usize> {
    let part_of_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '/' | '.');
    let mut from = 0;
    while let Some(at) = line[from..].find(needle).map(|i| i + from) {
        let before = line[..at].chars().next_back();
        let after = line[at + needle.len()..].chars().next();
        if !before.is_some_and(part_of_name) && !after.is_some_and(|c| c.is_alphanumeric()) {
            return Some(at);
        }
        from = at + needle.len();
    }
    None
}

/// Writes the rewrites to disk. A rewrite whose text is no longer on its line is an error, and
/// nothing is written.
pub fn apply(root: &Path, rewrites: &[Rewrite]) -> Result<()> {
    let mut by_file: BTreeMap<&str, Vec<&Rewrite>> = BTreeMap::new();
    for r in rewrites {
        by_file.entry(r.file.as_str()).or_default().push(r);
    }
    let mut done = Vec::new();
    for (file, list) in by_file {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path)?;
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        for r in list {
            let Some(line) = lines.get_mut(r.line - 1) else {
                bail!("{file}:{} is past the end of the file", r.line);
            };
            let Some(at) = find_token(line, &r.before) else {
                bail!("{file}:{}: {} is not on this line", r.line, r.before);
            };
            line.replace_range(at..at + r.before.len(), &r.after);
        }
        let mut new = lines.join("\n");
        if text.ends_with('\n') {
            new.push('\n');
        }
        done.push((path, new));
    }
    for (path, text) in done {
        std::fs::write(path, text)?;
    }
    Ok(())
}

pub fn render(rewrites: &[Rewrite], dry_run: bool) -> String {
    let mut out = String::new();
    for r in rewrites {
        out.push_str(&format!(
            "{}:{}  {} -> {}\n",
            r.file, r.line, r.before, r.after
        ));
    }
    let verb = if dry_run { "would change" } else { "changed" };
    out.push_str(&format!("{verb} {} ids and tags", rewrites.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec;

    // spec: format.R-016
    #[test]
    fn migrate_rewrites_old_ids_in_the_spec_tags_and_laws() {
        assert_eq!(new_id("R3").as_deref(), Some("R-003"));
        assert_eq!(new_id("S1").as_deref(), Some("ST-001"));
        assert_eq!(new_id("F1").as_deref(), Some("FL-001"));
        assert_eq!(new_id("I1").as_deref(), Some("IN-001"));
        assert_eq!(new_id("A12").as_deref(), Some("API-012"));
        assert_eq!(new_id("R-001"), None);

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        std::fs::create_dir_all(root.join("bend/login")).unwrap();
        let spec_text = "# Login\n- R1: a\n- R12: b\n```mermaid\nstateDiagram-v2\n  %% S1\n  A --> B\n```\n```openapi\npaths:\n  /x:\n    get:  # A1\n```\n";
        std::fs::write(root.join("specs/login.md"), spec_text).unwrap();
        std::fs::write(
            root.join("a_test.go"),
            "// spec: login.R1, login.R12\nfunc TestA() {}\n// spec: other.R1\nfunc TestB() {}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("bend/login/LAWS.bend"),
            "# spec: login.R12\nlaw x:\n  {x}\n",
        )
        .unwrap();
        let specs = spec::load_all(root).unwrap();
        let tags = crate::tags::scan(root);
        let rewrites = plan(&specs, &tags).unwrap();
        let text = render(&rewrites, true);
        assert!(text.contains("specs/login.md:2  R1 -> R-001"), "{text}");
        assert!(text.ends_with("would change 7 ids and tags"), "{text}");

        // --dry-run writes nothing; apply writes everything.
        assert_eq!(
            std::fs::read_to_string(root.join("specs/login.md")).unwrap(),
            spec_text
        );
        apply(root, &rewrites).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("specs/login.md")).unwrap(),
            "# Login\n- R-001: a\n- R-012: b\n```mermaid\nstateDiagram-v2\n  %% ST-001\n  A --> B\n```\n```openapi\npaths:\n  /x:\n    get:  # API-001\n```\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("a_test.go")).unwrap(),
            "// spec: login.R-001, login.R-012\nfunc TestA() {}\n// spec: other.R1\nfunc TestB() {}\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("bend/login/LAWS.bend")).unwrap(),
            "# spec: login.R-012\nlaw x:\n  {x}\n"
        );
        let specs = spec::load_all(root).unwrap();
        let ids: Vec<&str> = specs[0]
            .requirements
            .iter()
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(ids, ["R-001", "R-012", "ST-001", "API-001"]);

        // An id that would clash with one already there stops the plan.
        let clash = [spec::parse("x", "specs/x.md", "- R1: a\n- R-001: b\n")];
        assert!(plan(&clash, &[]).is_err());
    }
}
