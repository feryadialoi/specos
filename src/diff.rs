//! `specos diff`: what a change did to the specs and the Bend laws since a base commit. A
//! requirement or law that was removed, or a law whose statement changed, weakens what the
//! project promises, so it fails the diff unless removals are allowed.

use crate::spec::{self, SPECS_DIR, Spec};
use crate::tags;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Added,
    Changed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub change: Change,
    /// `requirement`, `law`, `success criterion` or `assumption`.
    pub kind: &'static str,
    /// The spec file or the LAWS.bend file.
    pub file: String,
    /// Its line now, or its line at the base when it was removed.
    pub line: usize,
    /// `posts.R3`, or a law's name.
    pub name: String,
    pub before: String,
    pub after: String,
}

impl Item {
    /// It lowers what the project promises: a requirement or law gone, or a law restated.
    pub fn weakens(&self) -> bool {
        match self.kind {
            "requirement" => self.change == Change::Removed,
            "law" => self.change != Change::Added,
            _ => false,
        }
    }

    /// A success criterion or assumption removed or changed: worth a reviewer's look, never a
    /// failure.
    pub fn warns(&self) -> bool {
        matches!(self.kind, "success criterion" | "assumption") && self.change != Change::Added
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Diff {
    pub base: String,
    pub items: Vec<Item>,
}

impl Diff {
    pub fn weakened(&self) -> bool {
        self.items.iter().any(Item::weakens)
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .context("running git")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The commit where the current branch left `base`.
pub fn merge_base(root: &Path, base: &str) -> Result<String> {
    Ok(git(root, &["merge-base", base, "HEAD"])
        .with_context(|| format!("no common commit with {base}; fetch it first"))?
        .trim()
        .to_string())
}

/// Files under `dir` at commit `rev`, relative to `root`, with their text.
fn files_at(root: &Path, rev: &str, dir: &str) -> Result<Vec<(String, String)>> {
    let list = git(root, &["ls-tree", "-r", "--name-only", rev, "--", dir])?;
    let mut out = Vec::new();
    for path in list.lines().filter(|p| !p.is_empty()) {
        let text = git(root, &["show", &format!("{rev}:./{path}")])?;
        out.push((path.to_string(), text));
    }
    Ok(out)
}

/// The specs at commit `rev`.
pub fn specs_at(root: &Path, rev: &str) -> Result<Vec<Spec>> {
    let mut specs = Vec::new();
    for (path, text) in files_at(root, rev, SPECS_DIR)? {
        let Some(rel) = path
            .strip_prefix(&format!("{SPECS_DIR}/"))
            .filter(|p| p.ends_with(".md"))
        else {
            continue;
        };
        let s = spec::parse(&spec::id_from_path(rel), &path, &text);
        if !s.is_empty() {
            specs.push(s);
        }
    }
    Ok(specs)
}

/// A law: the requirements it is tagged with, its statement and its line.
#[derive(Debug, Clone, PartialEq)]
struct Law {
    tags: Vec<String>,
    body: String,
    line: usize,
}

/// The tagged laws of one LAWS.bend, by name. A law's statement runs from its `law` line to the
/// next tag, law or definition, compared with its spacing ignored.
fn laws_in(file: &str, text: &str) -> BTreeMap<String, Law> {
    let lines: Vec<&str> = text.lines().collect();
    let mut laws: BTreeMap<String, Law> = BTreeMap::new();
    for tag in tags::scan_text(file, text) {
        let Some(name) = tag.test_name.clone() else {
            continue;
        };
        let law = laws.entry(name).or_insert_with(|| {
            let mut body = Vec::new();
            for l in lines.iter().skip(tag.test_line - 1) {
                let starts_next = !body.is_empty()
                    && ["law ", "def ", "type ", "#", "import "]
                        .iter()
                        .any(|p| l.starts_with(p));
                if starts_next {
                    break;
                }
                body.push(l.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            Law {
                tags: Vec::new(),
                body: body
                    .into_iter()
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n"),
                line: tag.test_line,
            }
        });
        law.tags.push(format!("{}.{}", tag.spec, tag.requirement));
        law.tags.sort();
        law.tags.dedup();
    }
    laws
}

fn is_laws_file(path: &str) -> bool {
    path.rsplit('/').next() == Some(crate::bend::LAWS_FILE)
}

/// The LAWS.bend files in the working tree under bend/, tracked or new.
fn laws_now(root: &Path) -> Result<Vec<(String, String)>> {
    let list = git(
        root,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "bend",
        ],
    )?;
    let mut out = Vec::new();
    for path in list.lines().filter(|p| is_laws_file(p)) {
        if let Ok(text) = std::fs::read_to_string(root.join(path)) {
            out.push((path.to_string(), text));
        }
    }
    Ok(out)
}

/// Compares two sets of specs and two sets of LAWS.bend files.
pub fn compare(
    base: &str,
    before: &[Spec],
    after: &[Spec],
    laws_before: &[(String, String)],
    laws_after: &[(String, String)],
) -> Diff {
    let mut items = Vec::new();
    let reqs = |specs: &[Spec]| {
        let mut m = BTreeMap::new();
        for s in specs {
            let lists = [
                ("requirement", &s.requirements),
                ("success criterion", &s.success),
                ("assumption", &s.assumptions),
            ];
            for (kind, list) in lists {
                for r in list {
                    m.insert(
                        format!("{}.{}", s.id, r.id),
                        (kind, s.path.clone(), r.line, r.text.clone()),
                    );
                }
            }
        }
        m
    };
    let (old, new) = (reqs(before), reqs(after));
    // `specos migrate` renames feed.R2 to feed.R-002: where the old id is gone and its new id
    // took its place, they are one item, compared under the new id.
    let renames: BTreeMap<String, String> = old
        .keys()
        .filter(|name| !new.contains_key(*name))
        .filter_map(|name| {
            let (spec, id) = name.rsplit_once('.')?;
            let to = format!("{spec}.{}", crate::migrate::new_id(id)?);
            (new.contains_key(&to) && !old.contains_key(&to)).then(|| (name.clone(), to))
        })
        .collect();
    let rename = |name: &String| renames.get(name).unwrap_or(name).clone();
    let old: BTreeMap<_, _> = old.into_iter().map(|(k, v)| (rename(&k), v)).collect();
    for (name, (kind, file, line, text)) in &new {
        match old.get(name) {
            None => items.push(Item {
                change: Change::Added,
                kind,
                file: file.clone(),
                line: *line,
                name: name.clone(),
                before: String::new(),
                after: text.clone(),
            }),
            Some((_, _, _, was)) if was != text => items.push(Item {
                change: Change::Changed,
                kind,
                file: file.clone(),
                line: *line,
                name: name.clone(),
                before: was.clone(),
                after: text.clone(),
            }),
            _ => {}
        }
    }
    for (name, (kind, file, line, text)) in &old {
        if !new.contains_key(name) {
            items.push(Item {
                change: Change::Removed,
                kind,
                file: file.clone(),
                line: *line,
                name: name.clone(),
                before: text.clone(),
                after: String::new(),
            });
        }
    }

    let laws = |files: &[(String, String)]| {
        let mut m = BTreeMap::new();
        for (file, text) in files.iter().filter(|(f, _)| is_laws_file(f)) {
            for (name, law) in laws_in(file, text) {
                m.insert((file.clone(), name), law);
            }
        }
        m
    };
    let (mut old, new) = (laws(laws_before), laws(laws_after));
    for law in old.values_mut() {
        law.tags = law.tags.iter().map(rename).collect();
        law.tags.sort();
        law.tags.dedup();
    }
    let show = |l: &Law| format!("[{}] {}", l.tags.join(", "), l.body);
    for ((file, name), law) in &new {
        let change = match old.get(&(file.clone(), name.clone())) {
            None => Some((Change::Added, String::new())),
            Some(was) if was.body != law.body || was.tags != law.tags => {
                Some((Change::Changed, show(was)))
            }
            _ => None,
        };
        if let Some((change, before)) = change {
            items.push(Item {
                change,
                kind: "law",
                file: file.clone(),
                line: law.line,
                name: name.clone(),
                before,
                after: show(law),
            });
        }
    }
    for ((file, name), law) in &old {
        if !new.contains_key(&(file.clone(), name.clone())) {
            items.push(Item {
                change: Change::Removed,
                kind: "law",
                file: file.clone(),
                line: law.line,
                name: name.clone(),
                before: show(law),
                after: String::new(),
            });
        }
    }
    items.sort_by(|a, b| (&a.file, a.line, &a.name).cmp(&(&b.file, b.line, &b.name)));
    Diff {
        base: base.to_string(),
        items,
    }
}

/// The diff of the working tree against where it left `base`.
pub fn diff(root: &Path, base: &str) -> Result<Diff> {
    let at = merge_base(root, base)?;
    let before = specs_at(root, &at)?;
    let after = spec::load_all(root)?;
    let laws_before: Vec<(String, String)> = files_at(root, &at, "bend")?
        .into_iter()
        .filter(|(p, _)| is_laws_file(p))
        .collect();
    let laws_after = laws_now(root)?;
    Ok(compare(base, &before, &after, &laws_before, &laws_after))
}

fn sign(c: Change) -> &'static str {
    match c {
        Change::Added => "+",
        Change::Changed => "~",
        Change::Removed => "-",
    }
}

fn label(i: &Item) -> String {
    if i.kind == "law" {
        format!("law {}", i.name)
    } else {
        i.name.clone()
    }
}

fn count(d: &Diff, kind: &str, change: Change) -> usize {
    d.items
        .iter()
        .filter(|i| i.kind == kind && i.change == change)
        .count()
}

fn totals(d: &Diff) -> String {
    let part = |kind: &str, plural: &str| {
        format!(
            "{} added, {} changed, {} removed {plural}",
            count(d, kind, Change::Added),
            count(d, kind, Change::Changed),
            count(d, kind, Change::Removed)
        )
    };
    let mut out = format!(
        "{}; {}",
        part("requirement", "requirements"),
        part("law", "laws")
    );
    for (kind, plural) in [
        ("success criterion", "success criteria"),
        ("assumption", "assumptions"),
    ] {
        if d.items.iter().any(|i| i.kind == kind) {
            out.push_str(&format!("; {}", part(kind, plural)));
        }
    }
    out
}

pub fn render(d: &Diff, allow_removals: bool) -> String {
    let mut out = String::new();
    let mut file = "";
    for i in &d.items {
        if i.file != file {
            file = &i.file;
            out.push_str(&format!("{file}\n"));
        }
        let text = match i.change {
            Change::Removed => i.before.clone(),
            Change::Changed => format!("{}\n      now: {}", i.before, i.after),
            Change::Added => i.after.clone(),
        };
        out.push_str(&format!("  {} {}  {}\n", sign(i.change), label(i), text));
    }
    out.push_str(&format!("since {}: {}", d.base, totals(d)));
    if d.weakened() {
        out.push_str(if allow_removals {
            "\nremovals allowed: a requirement or law was removed or a law restated"
        } else {
            "\nweakened: a requirement or law was removed or a law restated; review it, then allow it"
        });
    }
    out
}

pub fn summary(d: &Diff) -> String {
    let mut out = format!("### SpecOS: spec changes since `{}`\n\n", d.base);
    if d.items.is_empty() {
        out.push_str("No requirement or law changed.\n\n");
        return out;
    }
    out.push_str(&format!(
        "{}\n\n| | What | Where | Text |\n|---|---|---|---|\n",
        totals(d)
    ));
    for i in &d.items {
        let text = match i.change {
            Change::Changed => format!("{} → {}", i.before, i.after),
            Change::Removed => i.before.clone(),
            Change::Added => i.after.clone(),
        };
        let warn = if i.weakens() || i.warns() {
            " ⚠️"
        } else {
            ""
        };
        out.push_str(&format!(
            "| {}{warn} | `{}` | {}:{} | {} |\n",
            sign(i.change),
            label(i),
            i.file,
            i.line,
            text.replace('|', "\\|").replace('\n', " ")
        ));
    }
    out.push('\n');
    out
}

/// A GitHub annotation for each change that weakens the specs: an error, or a warning when
/// removals are allowed. A success criterion or assumption removed or changed is a warning.
pub fn annotations(d: &Diff, allow_removals: bool) -> Vec<String> {
    d.items
        .iter()
        .filter(|i| i.weakens() || i.warns())
        .map(|i| {
            let level = if allow_removals || !i.weakens() {
                "warning"
            } else {
                "error"
            };
            let what = match i.change {
                Change::Removed => "removed",
                _ if i.kind == "law" => "restated",
                _ => "changed",
            };
            format!(
                "::{level} file={},line={},title={} {what}::{}",
                i.file.replace(',', "%2C").replace(':', "%3A"),
                i.line,
                label(i).replace(',', "%2C").replace(':', "%3A"),
                i.before.replace('%', "%25").replace('\n', "%0A")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::parse;

    fn laws(text: &str) -> Vec<(String, String)> {
        vec![("bend/feed/LAWS.bend".to_string(), text.to_string())]
    }

    const LAWS: &str = "import ./model.bend as F\n\n# spec: feed.R1\nlaw zero:\n  for xs: List<Nat>\n  {F.limit(0n, xs) == []}\n\n# spec: feed.R1\nlaw cap:\n  {x}\n";

    // spec: diff.R1
    #[test]
    fn requirements_added_changed_and_removed_are_listed() {
        let before = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R1: a\n- R2: b\n- R3: c\n",
        )];
        let after = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R1: a\n- R2: b, newer\n- R4: d\n",
        )];
        let d = compare("main", &before, &after, &[], &[]);
        let got: Vec<(Change, &str)> = d
            .items
            .iter()
            .map(|i| (i.change, i.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Change::Changed, "feed.R2"),
                (Change::Removed, "feed.R3"),
                (Change::Added, "feed.R4")
            ]
        );
        assert!(d.weakened());
        let text = render(&d, false);
        assert!(text.contains("  - feed.R3  c\n"), "{text}");
        assert!(
            text.contains("  ~ feed.R2  b\n      now: b, newer\n"),
            "{text}"
        );
        assert!(text.contains("since main: 1 added, 1 changed, 1 removed requirements; 0 added, 0 changed, 0 removed laws"), "{text}");
        assert!(text.ends_with("review it, then allow it"), "{text}");

        // Only additions and restated requirements: nothing weakened.
        let d = compare(
            "main",
            &before[..],
            &[parse(
                "feed",
                "specs/feed.md",
                "# Feed\n- R1: a\n- R2: b\n- R3: c\n- R4: d\n",
            )],
            &[],
            &[],
        );
        assert!(!d.weakened());
    }

    // spec: format.R-016
    #[test]
    fn ids_moved_by_migrate_are_the_same_items() {
        let before = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R1: a\n- R2: b\n- R3: c\n",
        )];
        // R1 moved as it was, R2 moved and reworded, R3 removed.
        let after = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R-001: a\n- R-002: b, newer\n",
        )];
        let migrated = LAWS.replace("feed.R1", "feed.R-001");
        let d = compare("main", &before, &after, &laws(LAWS), &laws(&migrated));
        let got: Vec<(Change, &str)> = d
            .items
            .iter()
            .map(|i| (i.change, i.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Change::Changed, "feed.R-002"),
                (Change::Removed, "feed.R3")
            ]
        );

        // A migrate alone changes nothing.
        let after = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R-001: a\n- R-002: b\n- R-003: c\n",
        )];
        let d = compare("main", &before, &after, &laws(LAWS), &laws(&migrated));
        assert!(d.items.is_empty(), "{:?}", d.items);
        assert!(!d.weakened());
    }

    // spec: diff.R2
    #[test]
    fn a_law_removed_or_restated_weakens_and_spacing_does_not_count() {
        let d = compare(
            "main",
            &[],
            &[],
            &laws(LAWS),
            &laws(&LAWS.replace("  {F.limit(0n, xs) == []}", "    {F.limit(0n,  xs) == []}")),
        );
        assert!(d.items.is_empty(), "{:?}", d.items);

        let restated = LAWS.replace("{x}", "{y}");
        let d = compare("main", &[], &[], &laws(LAWS), &laws(&restated));
        assert_eq!(d.items.len(), 1);
        assert_eq!(
            (d.items[0].change, d.items[0].name.as_str()),
            (Change::Changed, "cap")
        );
        assert!(d.weakened());

        let removed = "import ./model.bend as F\n\n# spec: feed.R1\nlaw zero:\n  for xs: List<Nat>\n  {F.limit(0n, xs) == []}\n";
        let d = compare("main", &[], &[], &laws(LAWS), &laws(removed));
        assert_eq!(
            (d.items[0].change, d.items[0].name.as_str(), d.items[0].line),
            (Change::Removed, "cap", 9)
        );

        // A law tagged with another requirement is restated too.
        let retagged = LAWS.replacen("# spec: feed.R1\nlaw cap", "# spec: feed.R2\nlaw cap", 1);
        let d = compare("main", &[], &[], &laws(LAWS), &laws(&retagged));
        assert_eq!(d.items[0].before, "[feed.R1] law cap:\n{x}");
        assert_eq!(d.items[0].after, "[feed.R2] law cap:\n{x}");
    }

    // spec: diff.R3
    #[test]
    fn weakening_is_an_error_unless_removals_are_allowed() {
        let before = [parse("feed", "specs/feed.md", "# Feed\n- R1: a\n- R2: b\n")];
        let after = [parse("feed", "specs/feed.md", "# Feed\n- R1: a\n")];
        let d = compare("main", &before, &after, &[], &[]);
        assert_eq!(
            annotations(&d, false),
            ["::error file=specs/feed.md,line=3,title=feed.R2 removed::b"]
        );
        assert_eq!(
            annotations(&d, true),
            ["::warning file=specs/feed.md,line=3,title=feed.R2 removed::b"]
        );
        let md = summary(&d);
        assert!(
            md.contains("| - ⚠️ | `feed.R2` | specs/feed.md:3 | b |"),
            "{md}"
        );
    }

    // spec: format.R-012
    #[test]
    fn success_criteria_and_assumptions_changed_are_warnings() {
        let before = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R-001: a\n- SC-001: under 200 ms\n- SC-002: 90% first try\n- AS-001: one database\n",
        )];
        let after = [parse(
            "feed",
            "specs/feed.md",
            "# Feed\n- R-001: a\n- SC-001: under 500 ms\n- AS-001: two databases\n- AS-002: no mobile\n",
        )];
        let d = compare("main", &before, &after, &[], &[]);
        let got: Vec<(Change, &str, &str)> = d
            .items
            .iter()
            .map(|i| (i.change, i.kind, i.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Change::Changed, "success criterion", "feed.SC-001"),
                (Change::Changed, "assumption", "feed.AS-001"),
                (Change::Removed, "success criterion", "feed.SC-002"),
                (Change::Added, "assumption", "feed.AS-002"),
            ]
        );
        // Never a failure, always a warning.
        assert!(!d.weakened());
        assert_eq!(
            annotations(&d, false),
            [
                "::warning file=specs/feed.md,line=3,title=feed.SC-001 changed::under 200 ms",
                "::warning file=specs/feed.md,line=4,title=feed.AS-001 changed::one database",
                "::warning file=specs/feed.md,line=4,title=feed.SC-002 removed::90%25 first try",
            ]
        );
        let text = render(&d, false);
        assert!(
            text.ends_with("; 0 added, 1 changed, 1 removed success criteria; 1 added, 1 changed, 0 removed assumptions"),
            "{text}"
        );
    }

    // spec: diff.R4
    #[test]
    fn diffs_the_working_tree_against_the_merge_base() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = |args: &[&str]| {
            let ok = Command::new("git")
                .args(args)
                .current_dir(root)
                .output()
                .unwrap();
            assert!(
                ok.status.success(),
                "{}",
                String::from_utf8_lossy(&ok.stderr)
            );
        };
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.email", "t@t"]);
        run(&["config", "user.name", "t"]);
        std::fs::create_dir_all(root.join("specs")).unwrap();
        std::fs::create_dir_all(root.join("bend/feed")).unwrap();
        std::fs::write(root.join("specs/feed.md"), "# Feed\n- R1: a\n- R2: b\n").unwrap();
        std::fs::write(root.join("bend/feed/LAWS.bend"), LAWS).unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "base"]);
        run(&["switch", "-qc", "work"]);
        // Uncommitted changes count: R2 removed, a new law in a new file.
        std::fs::write(root.join("specs/feed.md"), "# Feed\n- R1: a\n").unwrap();
        std::fs::create_dir_all(root.join("bend/posts")).unwrap();
        std::fs::write(
            root.join("bend/posts/LAWS.bend"),
            "# spec: posts.R1\nlaw trims:\n  {x}\n",
        )
        .unwrap();
        let d = diff(root, "main").unwrap();
        let got: Vec<(Change, &str)> = d
            .items
            .iter()
            .map(|i| (i.change, i.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [(Change::Added, "trims"), (Change::Removed, "feed.R2")]
        );
    }
}
