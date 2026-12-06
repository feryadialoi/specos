//! Specs: markdown files under `specs/` whose list items `- R1: ...` are requirements.

use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const SPECS_DIR: &str = "specs";

#[derive(Debug, Clone, Serialize)]
pub struct Requirement {
    pub id: String,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Spec {
    /// The path under `specs/` without `.md`, such as `login` or `auth/login`.
    pub id: String,
    /// The path relative to the project root, such as `specs/login.md`.
    pub path: String,
    pub title: String,
    pub requirements: Vec<Requirement>,
    /// Mistakes in the file, such as a requirement id used twice.
    pub problems: Vec<String>,
}

impl Spec {
    pub fn requirement(&self, id: &str) -> Option<&Requirement> {
        self.requirements.iter().find(|r| r.id == id)
    }
}

/// The nearest folder at or above `start` that holds a `specs/` folder.
pub fn find_root(start: &Path) -> Option<PathBuf> {
    let start = start.canonicalize().ok()?;
    start
        .ancestors()
        .find(|dir| dir.join(SPECS_DIR).is_dir())
        .map(Path::to_path_buf)
}

/// Every spec under `root/specs`, sorted by id. Files without requirements are left out.
pub fn load_all(root: &Path) -> Result<Vec<Spec>> {
    let dir = root.join(SPECS_DIR);
    let mut specs = Vec::new();
    if !dir.is_dir() {
        return Ok(specs);
    }
    for entry in ignore::WalkBuilder::new(&dir).require_git(false).build() {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "md") || !path.is_file() {
            continue;
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let rel = path.strip_prefix(&dir).unwrap_or(path);
        let id = rel.with_extension("").to_string_lossy().replace('\\', "/");
        let spec = parse(
            &id,
            &format!("{SPECS_DIR}/{}", rel.to_string_lossy()),
            &text,
        );
        if !spec.requirements.is_empty() {
            specs.push(spec);
        }
    }
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(specs)
}

/// Turns what a person typed (`login`, `specs/login.md`, `login.md`) into a spec id.
pub fn normalize_id(name: &str) -> String {
    let name = name.trim().trim_start_matches("./");
    let name = name.strip_prefix("specs/").unwrap_or(name);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

pub fn parse(id: &str, path: &str, text: &str) -> Spec {
    let mut title = String::new();
    let mut requirements: Vec<Requirement> = Vec::new();
    let mut problems = Vec::new();
    // The requirement whose text can still continue on the next indented line.
    let mut open = false;

    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if title.is_empty()
            && let Some(t) = trimmed.strip_prefix("# ")
        {
            title = t.trim().to_string();
            continue;
        }
        if let Some((rid, rest)) = requirement_line(trimmed) {
            if requirements.iter().any(|r| r.id == rid) {
                problems.push(format!("{path}:{}: {rid} is used twice", i + 1));
            }
            requirements.push(Requirement {
                id: rid,
                text: rest,
                line: i + 1,
            });
            open = true;
            continue;
        }
        let continues = open
            && !trimmed.is_empty()
            && line.starts_with([' ', '\t'])
            && !trimmed.starts_with(['-', '*']);
        if continues {
            let req = requirements.last_mut().expect("open requirement");
            req.text.push(' ');
            req.text.push_str(trimmed);
        } else {
            open = false;
        }
    }
    if title.is_empty() {
        title = id.to_string();
    }
    Spec {
        id: id.to_string(),
        path: path.to_string(),
        title,
        requirements,
        problems,
    }
}

/// `- R1: text` or `* R12: text`, giving `("R1", "text")`.
fn requirement_line(line: &str) -> Option<(String, String)> {
    let rest = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?;
    let (rid, text) = rest.trim_start().split_once(':')?;
    is_requirement_id(rid).then(|| (rid.to_string(), text.trim().to_string()))
}

/// `R` followed by one or more digits.
pub fn is_requirement_id(s: &str) -> bool {
    s.len() > 1 && s.starts_with('R') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: specs.R1
    #[test]
    fn reads_title_and_requirements() {
        let text = "# Login\n\nIntro.\n\n- R1: Wrong password gives 401.\n* R2: Five failures lock\n  the account.\n- not a requirement\n";
        let spec = parse("login", "specs/login.md", text);
        assert_eq!(spec.title, "Login");
        assert_eq!(spec.requirements.len(), 2);
        assert_eq!(spec.requirements[0].id, "R1");
        assert_eq!(spec.requirements[0].line, 5);
        assert_eq!(spec.requirements[1].text, "Five failures lock the account.");
        assert!(spec.problems.is_empty());
    }

    // spec: specs.R2
    #[test]
    fn reports_a_requirement_id_used_twice() {
        let spec = parse("x", "specs/x.md", "- R1: a\n- R1: b\n");
        assert_eq!(spec.problems, vec!["specs/x.md:2: R1 is used twice"]);
    }

    // spec: specs.R3
    #[test]
    fn loads_nested_specs_and_skips_files_without_requirements() {
        let dir = tempfile::tempdir().unwrap();
        let specs = dir.path().join("specs");
        std::fs::create_dir_all(specs.join("auth")).unwrap();
        std::fs::write(specs.join("auth/login.md"), "# Login\n- R1: a\n").unwrap();
        std::fs::write(specs.join("README.md"), "# Notes\nnothing here\n").unwrap();
        let all = load_all(dir.path()).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "auth/login");
        assert_eq!(all[0].path, "specs/auth/login.md");
        assert_eq!(
            find_root(&specs.join("auth")).unwrap(),
            dir.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize_id("specs/login.md"), "login");
        assert_eq!(normalize_id("./specs/auth/login.md"), "auth/login");
        assert_eq!(normalize_id("login"), "login");
    }
}
