//! Specs: markdown files under `specs/` whose list items `- R-001: ...` (or the older
//! `- R1: ...`) are requirements, with acceptance criteria, success criteria and assumptions.

use crate::diagram;
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const SPECS_DIR: &str = "specs";

/// What an id marks. Every kind but success criteria and assumptions must be proven before the
/// agent may stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// `R-001`, `FR-001` (spec-kit) or `R1`.
    Requirement,
    /// `AC-001`: a Given/When/Then example under a requirement.
    Acceptance,
    /// `ST-001` or `S1`, in a Mermaid state diagram.
    State,
    /// `FL-001` or `F1`, in a Mermaid sequence diagram.
    Flow,
    /// `IN-001` or `I1`, in a Mermaid C4 diagram.
    Integration,
    /// `API-001` or `A1`, in an OpenAPI block.
    Api,
    /// `SC-001`: measured, never blocking.
    Success,
    /// `AS-001`: taken as true, never tested.
    Assumption,
}

impl Kind {
    /// The kind an id names: `R-001` and the like (a kind, a hyphen, three or more digits), or
    /// an old id such as `R1`. None when it is no id.
    pub fn of(id: &str) -> Option<Kind> {
        if let Some((prefix, digits)) = id.split_once('-') {
            if digits.len() < 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            return match prefix {
                "R" | "FR" => Some(Kind::Requirement),
                "AC" => Some(Kind::Acceptance),
                "ST" => Some(Kind::State),
                "FL" => Some(Kind::Flow),
                "IN" => Some(Kind::Integration),
                "API" => Some(Kind::Api),
                "SC" => Some(Kind::Success),
                "AS" => Some(Kind::Assumption),
                _ => None,
            };
        }
        let mut chars = id.chars();
        let first = chars.next()?;
        let digits = chars.as_str();
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        match first {
            'R' => Some(Kind::Requirement),
            'S' => Some(Kind::State),
            'F' => Some(Kind::Flow),
            'I' => Some(Kind::Integration),
            'A' => Some(Kind::Api),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Kind::Requirement => "requirement",
            Kind::Acceptance => "acceptance criterion",
            Kind::State => "state",
            Kind::Flow => "flow",
            Kind::Integration => "integration",
            Kind::Api => "API",
            Kind::Success => "success criterion",
            Kind::Assumption => "assumption",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Requirement {
    pub id: String,
    pub kind: Kind,
    pub text: String,
    pub line: usize,
    /// For an acceptance criterion: the requirement it is indented under.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The reason, from an indented `Why:` line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Spec {
    /// The path under `specs/` without `.md`, such as `login` or `auth/login`; a spec-kit
    /// `specs/<folder>/spec.md` is `<folder>`.
    pub id: String,
    /// The path relative to the project root, such as `specs/login.md`.
    pub path: String,
    pub title: String,
    /// Everything that must be proven: requirements, their acceptance criteria, and the ids in
    /// diagrams and the API.
    pub requirements: Vec<Requirement>,
    /// Success criteria: shown as measured or not, never blocking.
    pub success: Vec<Requirement>,
    /// Assumptions: listed, never tested.
    pub assumptions: Vec<Requirement>,
    /// Mistakes in the file, such as a requirement id used twice.
    pub problems: Vec<String>,
    /// Diagrams and API blocks that would not be drawn, or drawn wrong: the line and why.
    #[serde(skip)]
    pub bad_blocks: Vec<(usize, String)>,
}

impl Spec {
    pub fn requirement(&self, id: &str) -> Option<&Requirement> {
        self.requirements.iter().find(|r| r.id == id)
    }

    pub fn success_criterion(&self, id: &str) -> Option<&Requirement> {
        self.success.iter().find(|r| r.id == id)
    }

    pub fn assumption(&self, id: &str) -> Option<&Requirement> {
        self.assumptions.iter().find(|r| r.id == id)
    }

    /// Nothing in it: not a spec.
    pub fn is_empty(&self) -> bool {
        self.requirements.is_empty() && self.success.is_empty() && self.assumptions.is_empty()
    }
}

/// A spec's id from its path under `specs/`: `auth/login.md` is `auth/login`, and a spec-kit
/// `001-login/spec.md` is `001-login`.
pub fn id_from_path(rel: &str) -> String {
    let rel = rel.replace('\\', "/");
    let id = rel.strip_suffix(".md").unwrap_or(&rel);
    match id.strip_suffix("/spec") {
        Some(folder) if !folder.is_empty() => folder.to_string(),
        _ => id.to_string(),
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
        let rel = path.strip_prefix(&dir).unwrap_or(path).to_string_lossy();
        let spec = parse(
            &id_from_path(&rel),
            &format!("{SPECS_DIR}/{}", rel.replace('\\', "/")),
            &text,
        );
        if !spec.is_empty() {
            specs.push(spec);
        }
    }
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(specs)
}

/// Turns what a person typed (`login`, `specs/login.md`, `login.md`,
/// `specs/001-login/spec.md`) into a spec id.
pub fn normalize_id(name: &str) -> String {
    let name = name.trim().trim_start_matches("./");
    let name = name.strip_prefix("specs/").unwrap_or(name);
    if name.ends_with(".md") {
        id_from_path(name)
    } else {
        name.to_string()
    }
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
    // Every id in file order; split by kind at the end.
    let mut requirements: Vec<Requirement> = Vec::new();
    let mut problems = Vec::new();
    // The requirement whose text can still continue on the next indented line.
    let mut open = false;
    let mut fence = Fence::None;
    // A Mermaid id waiting for the diagram line below it: (id, line of the id).
    let mut waiting: Option<(String, usize)> = None;
    // The requirement an indented `AC-` item belongs to: (its id, its indent).
    let mut parent: Option<(String, usize)> = None;
    // Acceptance criteria under no requirement, reported after the rest.
    let mut orphans: Vec<String> = Vec::new();
    // The fenced block being read: its first line, what follows its fence, and its lines.
    let mut block: Option<(usize, &str, Vec<&str>)> = None;
    let mut bad_blocks = Vec::new();
    let mut add = |requirements: &mut Vec<Requirement>, rid: String, text: String, line: usize| {
        if requirements.iter().any(|r| r.id == rid) {
            problems.push(format!("{path}:{line}: {rid} is used twice"));
        }
        requirements.push(Requirement {
            kind: Kind::of(&rid).expect("only ids are added"),
            id: rid,
            text,
            line,
            parent: None,
            why: None,
        });
    };

    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(info) = trimmed.strip_prefix("```") {
            match block.take() {
                None => block = Some((i + 1, info, Vec::new())),
                Some((start, info, body)) => {
                    let found = diagram::problems(info, &body).into_iter();
                    bad_blocks.extend(found.map(|(at, message)| (start + at, message)));
                }
            }
            fence = match fence {
                Fence::None => match info.split_whitespace().next().unwrap_or("") {
                    language if diagram::is_diagram(language) => Fence::Mermaid,
                    language if diagram::is_openapi(language) => {
                        Fence::OpenApi(ApiPlace::default())
                    }
                    _ => Fence::Other,
                },
                _ => Fence::None,
            };
            waiting = None;
            open = false;
            parent = None;
            continue;
        }
        if let Some((_, _, body)) = &mut block {
            body.push(line);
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
        let indent = line.len() - line.trim_start().len();
        if let Some((rid, rest)) = requirement_line(trimmed) {
            let kind = Kind::of(&rid).expect("an id");
            add(&mut requirements, rid.clone(), rest, i + 1);
            match kind {
                Kind::Requirement => parent = Some((rid, indent)),
                Kind::Acceptance => {
                    let owner = parent.as_ref().filter(|(_, at)| indent > *at);
                    match owner {
                        Some((pid, _)) => {
                            requirements.last_mut().expect("just added").parent =
                                Some(pid.clone());
                        }
                        None => orphans.push(format!(
                            "{path}:{}: {rid} is under no requirement; indent it under the requirement it proves",
                            i + 1
                        )),
                    }
                }
                _ => parent = None,
            }
            open = true;
            continue;
        }
        if open
            && indent > 0
            && let Some(why) = trimmed.strip_prefix("Why:")
        {
            requirements.last_mut().expect("open requirement").why = Some(why.trim().to_string());
            open = false;
            continue;
        }
        let continues =
            open && !trimmed.is_empty() && indent > 0 && !trimmed.starts_with(['-', '*']);
        if continues {
            let req = requirements.last_mut().expect("open requirement");
            req.text.push(' ');
            req.text.push_str(trimmed);
        } else {
            open = false;
            if indent == 0 && !trimmed.is_empty() {
                parent = None;
            }
        }
    }
    if title.is_empty() {
        title = id.to_string();
    }
    problems.extend(orphans);
    let (success, rest): (Vec<_>, Vec<_>) = requirements
        .into_iter()
        .partition(|r| r.kind == Kind::Success);
    let (assumptions, requirements): (Vec<_>, Vec<_>) =
        rest.into_iter().partition(|r| r.kind == Kind::Assumption);
    Spec {
        id: id.to_string(),
        path: path.to_string(),
        title,
        requirements,
        success,
        assumptions,
        problems,
        bad_blocks,
    }
}

/// `- R-001: text`, `* R12: text` or spec-kit's `- **FR-001**: text`, giving the id and the
/// text.
fn requirement_line(line: &str) -> Option<(String, String)> {
    let rest = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?
        .trim_start();
    let (rid, text) = match rest.strip_prefix("**") {
        Some(bold) => {
            let (rid, after) = bold.split_once("**")?;
            (rid, after.strip_prefix(':')?)
        }
        None => rest.split_once(':')?,
    };
    is_requirement_id(rid).then(|| (rid.to_string(), text.trim().to_string()))
}

/// An id of any kind: `R-001`, `AC-001`, `ST-001`, `FL-001`, `IN-001`, `API-001`, `SC-001`,
/// `AS-001`, spec-kit's `FR-001`, or an old one such as `R1`, `S1`, `F1`, `I1`, `A1`.
pub fn is_requirement_id(s: &str) -> bool {
    Kind::of(s).is_some()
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
            ```c4\n\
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

    // spec: format.R-001
    #[test]
    fn an_id_is_a_kind_a_hyphen_and_three_or_more_digits() {
        let kinds: Vec<_> = [
            "R-001", "AC-001", "ST-001", "FL-001", "IN-001", "API-001", "SC-001", "AS-001",
            "R-1234",
        ]
        .iter()
        .map(|id| Kind::of(id))
        .collect();
        assert_eq!(
            kinds,
            [
                Some(Kind::Requirement),
                Some(Kind::Acceptance),
                Some(Kind::State),
                Some(Kind::Flow),
                Some(Kind::Integration),
                Some(Kind::Api),
                Some(Kind::Success),
                Some(Kind::Assumption),
                Some(Kind::Requirement),
            ]
        );
        for not_an_id in ["R-01", "X-001", "AC1", "R-00a", "R-", "-001", "AC", ""] {
            assert_eq!(Kind::of(not_an_id), None, "{not_an_id}");
        }
    }

    // spec: format.R-002
    #[test]
    fn new_ids_are_read_where_the_old_ones_were() {
        let text = "# Posts\n\
            - R-001: a post is saved\n\
            - SC-001: saving takes under 50 ms\n\
            - AS-001: one database\n\
            ```mermaid\n\
            stateDiagram-v2\n\
            \x20 %% ST-001\n\
            \x20 [*] --> Pending: create\n\
            ```\n\
            ```mermaid\n\
            sequenceDiagram\n\
            \x20 %% FL-001: create a post\n\
            \x20 %% IN-001: call moderation\n\
            ```\n\
            ```openapi\n\
            paths:\n\
            \x20 /posts:\n\
            \x20   post:   # API-001\n\
            ```\n";
        let spec = parse("posts", "specs/posts.md", text);
        let got: Vec<(&str, Kind, &str)> = spec
            .requirements
            .iter()
            .map(|r| (r.id.as_str(), r.kind, r.text.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("R-001", Kind::Requirement, "a post is saved"),
                ("ST-001", Kind::State, "[*] --> Pending: create"),
                ("FL-001", Kind::Flow, "create a post"),
                ("IN-001", Kind::Integration, "call moderation"),
                ("API-001", Kind::Api, "POST /posts"),
            ]
        );
        assert_eq!(spec.success[0].id, "SC-001");
        assert_eq!(spec.assumptions[0].id, "AS-001");
        assert!(spec.problems.is_empty(), "{:?}", spec.problems);
    }

    // spec: format.R-003
    #[test]
    fn old_and_new_ids_live_side_by_side() {
        let spec = parse(
            "x",
            "specs/x.md",
            "- R1: old\n- R-001: new\n```mermaid\n%% S1: a\n%% ST-001: b\n```\n",
        );
        let ids: Vec<&str> = spec.requirements.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["R1", "R-001", "S1", "ST-001"]);
        assert!(spec.problems.is_empty(), "{:?}", spec.problems);
    }

    // spec: format.R-005
    #[test]
    fn an_acceptance_criterion_belongs_to_the_requirement_above_it() {
        let text = "# Login\n\
            ## Requirements\n\
            - R-001: lock after 5 wrong passwords\n\
            \x20 - AC-001: Given 5 wrong, when right, then 423\n\
            \n\
            \x20 - AC-002: Given 4 wrong, when right, then 200\n\
            - R-002: sign in\n\
            \x20 - AC-003: Given the right password, then 200\n\
            ## Notes\n\
            - AC-004: Given nothing, then nothing\n";
        let spec = parse("login", "specs/login.md", text);
        let parents: Vec<(&str, Option<&str>)> = spec
            .requirements
            .iter()
            .map(|r| (r.id.as_str(), r.parent.as_deref()))
            .collect();
        assert_eq!(
            parents,
            [
                ("R-001", None),
                ("AC-001", Some("R-001")),
                ("AC-002", Some("R-001")),
                ("R-002", None),
                ("AC-003", Some("R-002")),
                ("AC-004", None),
            ]
        );
        assert_eq!(
            spec.problems,
            [
                "specs/login.md:10: AC-004 is under no requirement; indent it under the requirement it proves"
            ]
        );
    }

    // spec: format.R-009
    #[test]
    fn a_why_line_is_the_reason_not_the_text() {
        let spec = parse(
            "login",
            "specs/login.md",
            "- R-001: lock after 5\n  wrong passwords\n  Why: stops guessing.\n  - AC-001: Given 5, then 423\n",
        );
        let r = &spec.requirements[0];
        assert_eq!(r.text, "lock after 5 wrong passwords");
        assert_eq!(r.why.as_deref(), Some("stops guessing."));
        assert_eq!(spec.requirements[1].parent.as_deref(), Some("R-001"));
    }

    // spec: format.R-013
    #[test]
    fn spec_kit_bold_lines_are_requirements_and_success_criteria() {
        let text = "# Feature Specification: Login\n\
            ### Functional Requirements\n\
            - **FR-001**: System MUST return 401 for a wrong password\n\
            - **FR-002**: System MUST lock after 5 tries\n\
            ### Measurable Outcomes\n\
            - **SC-001**: Users sign in in under 2 seconds\n\
            - **Key Entity**: not an id\n";
        let spec = parse("001-login", "specs/001-login/spec.md", text);
        let got: Vec<(&str, Kind, &str)> = spec
            .requirements
            .iter()
            .map(|r| (r.id.as_str(), r.kind, r.text.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "FR-001",
                    Kind::Requirement,
                    "System MUST return 401 for a wrong password"
                ),
                (
                    "FR-002",
                    Kind::Requirement,
                    "System MUST lock after 5 tries"
                ),
            ]
        );
        assert_eq!(spec.success[0].id, "SC-001");
        assert_eq!(spec.success[0].text, "Users sign in in under 2 seconds");
    }

    // spec: format.R-014
    #[test]
    fn a_spec_kit_spec_is_named_after_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let specs = dir.path().join("specs");
        std::fs::create_dir_all(specs.join("001-login")).unwrap();
        std::fs::write(
            specs.join("001-login/spec.md"),
            "# Login\n- **FR-001**: System MUST return 401\n",
        )
        .unwrap();
        std::fs::write(specs.join("001-login/tasks.md"), "- [ ] T001 Setup\n").unwrap();
        let all = load_all(dir.path()).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "001-login");
        assert_eq!(all[0].path, "specs/001-login/spec.md");
        assert_eq!(normalize_id("specs/001-login/spec.md"), "001-login");
        assert_eq!(normalize_id("001-login"), "001-login");
        let tags =
            crate::tags::scan_text("a_test.go", "// spec: 001-login.FR-001\nfunc TestA() {}\n");
        assert_eq!(
            (tags[0].spec.as_str(), tags[0].requirement.as_str()),
            ("001-login", "FR-001")
        );
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize_id("specs/login.md"), "login");
        assert_eq!(normalize_id("./specs/auth/login.md"), "auth/login");
        assert_eq!(normalize_id("login"), "login");
    }
}
