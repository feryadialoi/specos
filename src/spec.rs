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

/// The kind of fenced block a line sits in.
enum Fence {
    None,
    /// A ```mermaid block: `%% S1` on its own line names the diagram line below it.
    Mermaid,
    /// A ```openapi block (YAML): `# A1` after an operation or response names it.
    OpenApi(ApiPlace),
    Other,
}

/// Where in an OpenAPI document the reader is: the path and method above the current line.
#[derive(Default)]
struct ApiPlace {
    path: String,
    method: String,
}

pub fn parse(id: &str, path: &str, text: &str) -> Spec {
    let mut title = String::new();
    let mut requirements: Vec<Requirement> = Vec::new();
    let mut problems = Vec::new();
    // The requirement whose text can still continue on the next indented line.
    let mut open = false;
    let mut fence = Fence::None;
    // A Mermaid id waiting for the diagram line below it: (id, line of the id).
    let mut waiting: Option<(String, usize)> = None;
    let mut add = |requirements: &mut Vec<Requirement>, rid: String, text: String, line: usize| {
        if requirements.iter().any(|r| r.id == rid) {
            problems.push(format!("{path}:{line}: {rid} is used twice"));
        }
        requirements.push(Requirement {
            id: rid,
            text,
            line,
        });
    };

    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(info) = trimmed.strip_prefix("```") {
            fence = match fence {
                Fence::None => match info.split_whitespace().next() {
                    Some("mermaid") => Fence::Mermaid,
                    Some("openapi") => Fence::OpenApi(ApiPlace::default()),
                    _ => Fence::Other,
                },
                _ => Fence::None,
            };
            waiting = None;
            open = false;
            continue;
        }
        match &mut fence {
            Fence::None => {}
            Fence::Other => continue,
            Fence::Mermaid => {
                if let Some(rest) = trimmed.strip_prefix("%%") {
                    if let Some((rid, text)) = marked_id(rest) {
                        if text.is_empty() {
                            waiting = Some((rid, i + 1));
                        } else {
                            add(&mut requirements, rid, text, i + 1);
                        }
                    }
                } else if !trimmed.is_empty()
                    && let Some((rid, line)) = waiting.take()
                {
                    add(&mut requirements, rid, diagram_text(trimmed), line);
                }
                continue;
            }
            Fence::OpenApi(place) => {
                let (code, comment) = yaml_comment(line);
                place.follow(code);
                if let Some((rid, text)) = comment.and_then(marked_id) {
                    let text = if text.is_empty() {
                        place.describe(code)
                    } else {
                        text
                    };
                    add(&mut requirements, rid, text, i + 1);
                }
                continue;
            }
        }
        if title.is_empty()
            && let Some(t) = trimmed.strip_prefix("# ")
        {
            title = t.trim().to_string();
            continue;
        }
        if let Some((rid, rest)) = requirement_line(trimmed) {
            add(&mut requirements, rid, rest, i + 1);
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

/// A letter for the kind of requirement followed by one or more digits: `R` a written
/// requirement, `S` a state transition, `F` a flow, `I` an integration, `A` an API operation or
/// response.
pub fn is_requirement_id(s: &str) -> bool {
    s.len() > 1
        && s.starts_with(['R', 'S', 'F', 'I', 'A'])
        && s[1..].bytes().all(|b| b.is_ascii_digit())
}

/// The text after a comment marker: ` S1` gives `("S1", "")`, ` F1: create a post` gives
/// `("F1", "create a post")`. Anything else is an ordinary comment.
fn marked_id(rest: &str) -> Option<(String, String)> {
    let rest = rest.trim();
    let end = rest
        .find(|c: char| c == ':' || c.is_whitespace())
        .unwrap_or(rest.len());
    let rid = &rest[..end];
    is_requirement_id(rid).then(|| {
        let text = rest[end..].trim_start_matches(':').trim();
        (rid.to_string(), text.to_string())
    })
}

/// A Mermaid line as a requirement's text. A C4 relation `Rel(feed, mod, "checks each post",
/// "HTTP")` reads `feed -> mod: checks each post (HTTP)`; other lines stay as written.
fn diagram_text(line: &str) -> String {
    let inner = line
        .split_once('(')
        .filter(|(name, _)| name.starts_with("Rel") || name.starts_with("BiRel"))
        .and_then(|(_, rest)| rest.strip_suffix(')'));
    let Some(inner) = inner else {
        return line.to_string();
    };
    let parts: Vec<&str> = inner
        .split(',')
        .map(|p| p.trim().trim_matches('"'))
        .collect();
    match parts.as_slice() {
        [from, to, label] => format!("{from} -> {to}: {label}"),
        [from, to, label, tech, ..] => format!("{from} -> {to}: {label} ({tech})"),
        _ => line.to_string(),
    }
}

/// Splits a YAML line into its code and the text of its comment, if any. A `#` starts a comment
/// at the line's start or after a space, and not inside quotes (`'#/components/...'`).
fn yaml_comment(line: &str) -> (&str, Option<&str>) {
    let mut quote = None;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c == '#' && prev.is_whitespace() => return (&line[..i], Some(&line[i + 1..])),
            None => {}
        }
        prev = c;
    }
    (line, None)
}

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

impl ApiPlace {
    /// Notes the path (`/posts/{id}:`) or method (`post:`) a YAML line opens.
    fn follow(&mut self, code: &str) {
        let key = code.trim().strip_suffix(':').unwrap_or("");
        let key = key.trim_matches(['\'', '"']);
        if key.starts_with('/') {
            self.path = key.to_string();
            self.method.clear();
        } else if METHODS.contains(&key) {
            self.method = key.to_uppercase();
        }
    }

    /// The text of an API requirement whose comment has none: `POST /posts` for an operation,
    /// `POST /posts -> 400 Body too long` for a response.
    fn describe(&self, code: &str) -> String {
        let op = format!("{} {}", self.method, self.path).trim().to_string();
        let (key, value) = code.trim().split_once(':').unwrap_or((code.trim(), ""));
        let key = key.trim().trim_matches(['\'', '"']);
        let status = key.len() == 3 && key.bytes().all(|b| b.is_ascii_digit())
            || key == "default"
            || key.ends_with("XX");
        if !status {
            return op;
        }
        let value = value.trim().trim_matches(['{', '}']).trim();
        let description = value
            .strip_prefix("description:")
            .map(|d| d.trim().trim_matches(['\'', '"']))
            .filter(|d| !d.is_empty());
        match description {
            Some(d) => format!("{op} -> {key} {d}"),
            None => format!("{op} -> {key}"),
        }
    }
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

    // spec: specs.R4
    #[test]
    fn reads_requirements_from_mermaid_diagrams() {
        let text = "# Posts\n\
            ```mermaid\n\
            stateDiagram-v2\n\
            \x20 %% S1\n\
            \x20 [*] --> Pending: create\n\
            \x20 %% plain comment\n\
            \x20 Pending --> Published: approved\n\
            ```\n\
            ```mermaid\n\
            sequenceDiagram\n\
            \x20 %% F1: create a post\n\
            \x20 Reader->>API: POST /posts\n\
            ```\n\
            ```mermaid\n\
            C4Context\n\
            \x20 %% I1\n\
            \x20 Rel(feed, mod, \"checks each post\", \"HTTP\")\n\
            ```\n";
        let spec = parse("posts", "specs/posts.md", text);
        let got: Vec<(&str, &str, usize)> = spec
            .requirements
            .iter()
            .map(|r| (r.id.as_str(), r.text.as_str(), r.line))
            .collect();
        assert_eq!(
            got,
            vec![
                ("S1", "[*] --> Pending: create", 4),
                ("F1", "create a post", 11),
                ("I1", "feed -> mod: checks each post (HTTP)", 16),
            ]
        );
    }

    // spec: specs.R5
    #[test]
    fn reads_requirements_from_openapi_blocks() {
        let text = "```openapi\n\
            paths:\n\
            \x20 /posts:\n\
            \x20   post:                          # A1\n\
            \x20     requestBody:\n\
            \x20       schema: { $ref: '#/components/schemas/Post' }\n\
            \x20     responses:\n\
            \x20       '201': { description: Created }   # A2\n\
            \x20       '400':                      # A3: a body over 280 characters\n\
            \x20 /posts/{id}:\n\
            \x20   delete:\n\
            \x20     responses:\n\
            \x20       '404': { description: No such post }  # A4\n\
            ```\n";
        let spec = parse("posts", "specs/posts.md", text);
        let got: Vec<(&str, &str)> = spec
            .requirements
            .iter()
            .map(|r| (r.id.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("A1", "POST /posts"),
                ("A2", "POST /posts -> 201 Created"),
                ("A3", "a body over 280 characters"),
                ("A4", "DELETE /posts/{id} -> 404 No such post"),
            ]
        );
    }

    // spec: specs.R6
    #[test]
    fn ignores_list_lines_inside_other_code_blocks() {
        let text = "- R1: real\n```markdown\n- R2: an example\n```\n```erDiagram\n```\n";
        let spec = parse("x", "specs/x.md", text);
        assert_eq!(spec.requirements.len(), 1);
        let dup = parse("x", "specs/x.md", "- S1: a\n```mermaid\n%% S1: b\n```\n");
        assert_eq!(dup.problems, vec!["specs/x.md:3: S1 is used twice"]);
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize_id("specs/login.md"), "login");
        assert_eq!(normalize_id("./specs/auth/login.md"), "auth/login");
        assert_eq!(normalize_id("login"), "login");
    }
}
