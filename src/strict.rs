//! `specos check --strict`: a test that still passes without the code it is meant to prove
//! proves nothing. For each requirement whose tests or spec changed since the base, the code
//! changed since then is put back as it was, in a separate git worktree, and the requirement's
//! tests run again there: a requirement whose tests still pass is reported as a warning. It is
//! not an error: a new requirement may keep behaviour that was already there, which rightly
//! passes without the change.

use crate::check::{self, Runner, Status};
use crate::diff::merge_base;
use crate::spec::{SPECS_DIR, Spec};
use crate::tags::Tag;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Strict {
    pub base: String,
    /// The code files put back as they were at the base.
    pub code: Vec<String>,
    /// The requirements tried without the change.
    pub tried: Vec<String>,
    /// Those whose tests passed anyway.
    pub hollow: Vec<Hollow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hollow {
    pub spec: String,
    pub path: String,
    pub requirement: String,
    pub line: usize,
    pub text: String,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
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

fn lines(s: &str) -> impl Iterator<Item = String> + '_ {
    s.lines().filter(|l| !l.is_empty()).map(str::to_string)
}

/// The files changed since `at`, committed or not, and new files, relative to `root`.
fn changed_files(root: &Path, at: &str) -> Result<BTreeSet<String>> {
    let mut files: BTreeSet<String> =
        lines(&git(root, &["diff", "--name-only", "--relative", at])?).collect();
    files.extend(lines(&git(
        root,
        &["ls-files", "--others", "--exclude-standard"],
    )?));
    Ok(files)
}

fn is_law_file(path: &str) -> bool {
    path.rsplit('/').next() == Some(crate::bend::LAWS_FILE)
}

/// A git worktree in a temporary folder, removed when dropped.
struct Worktree {
    repo: PathBuf,
    dir: PathBuf,
}

impl Worktree {
    fn add(root: &Path) -> Result<Self> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("specos-strict-{}-{stamp}", std::process::id()));
        let path = dir.display().to_string();
        git(
            root,
            &["worktree", "add", "--detach", "--quiet", &path, "HEAD"],
        )?;
        Ok(Worktree {
            repo: root.to_path_buf(),
            dir,
        })
    }
}

impl Drop for Worktree {
    fn drop(&mut self) {
        let path = self.dir.display().to_string();
        let _ = git(&self.repo, &["worktree", "remove", "--force", &path]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Tries every requirement that passed in `report` and is new since `base` (added or reworded,
/// or with a new test tag), with the other changed files as they were at the base.
pub fn strict(
    root: &Path,
    base: &str,
    specs: &[Spec],
    tags: &[Tag],
    report: &check::Report,
    runner: &dyn Runner,
) -> Result<Strict> {
    let at = merge_base(root, base)?;
    let changed = changed_files(root, &at)?;
    let tag_files: BTreeSet<&str> = tags.iter().map(|t| t.file.as_str()).collect();
    let code: Vec<String> = changed
        .iter()
        .filter(|f| {
            !tag_files.contains(f.as_str())
                && !f.starts_with(&format!("{SPECS_DIR}/"))
                && !f.starts_with("bend/")
        })
        .cloned()
        .collect();

    // Requirements that pass and are new to this change: added or reworded in their spec, or
    // with a test tag that was not there at the base. One that was already there, unchanged,
    // already held before the change, so its tests passing without it proves nothing.
    let old_text: std::collections::BTreeMap<String, String> = crate::diff::specs_at(root, &at)?
        .into_iter()
        .flat_map(|s| {
            s.requirements
                .into_iter()
                .map(move |r| (format!("{}.{}", s.id, r.id), r.text))
        })
        .collect();
    let mut old_tags = BTreeSet::new();
    for f in tag_files.iter().filter(|f| changed.contains(**f)) {
        let text = git(root, &["show", &format!("{at}:./{f}")]).unwrap_or_default();
        for t in crate::tags::scan_text(f, &text) {
            old_tags.insert((t.file, t.spec, t.requirement, t.test_name));
        }
    }
    let mut tried = Vec::new();
    for s in &report.specs {
        for r in s.requirements.iter().filter(|r| r.status == Status::Pass) {
            let key = format!("{}.{}", s.id, r.id);
            let reworded = old_text.get(&key) != Some(&r.text);
            let new_tag = tags.iter().any(|t| {
                t.spec == s.id
                    && t.requirement == r.id
                    && !is_law_file(&t.file)
                    && changed.contains(&t.file)
                    && !old_tags.contains(&(
                        t.file.clone(),
                        t.spec.clone(),
                        t.requirement.clone(),
                        t.test_name.clone(),
                    ))
            });
            let has_tests = r.tests.iter().any(|t| t.run.law.is_none());
            if has_tests && (reworded || new_tag) {
                tried.push((s.id.clone(), r.id.clone()));
            }
        }
    }
    let mut out = Strict {
        base: base.to_string(),
        code: code.clone(),
        tried: tried.iter().map(|(s, r)| format!("{s}.{r}")).collect(),
        hollow: Vec::new(),
    };
    if code.is_empty() || tried.is_empty() {
        return Ok(out);
    }

    let tree = Worktree::add(root)?;
    let prefix = git(root, &["rev-parse", "--show-prefix"])?
        .trim()
        .to_string();
    let other = tree.dir.join(&prefix);
    // The working tree as it is now, then the code as it was.
    for f in &changed {
        let from = root.join(f);
        let to = other.join(f);
        if from.is_file() {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&from, &to).with_context(|| format!("copying {f}"))?;
        } else {
            let _ = std::fs::remove_file(&to);
        }
    }
    let at_base: BTreeSet<String> = lines(&git(
        &other,
        &["ls-tree", "-r", "--name-only", &at, "--", "."],
    )?)
    .collect();
    for f in &code {
        if at_base.contains(f) {
            git(&other, &["checkout", &at, "--", f])?;
        } else {
            let _ = std::fs::remove_file(other.join(f));
        }
    }

    let chosen: Vec<Spec> = specs
        .iter()
        .filter(|s| tried.iter().any(|(id, _)| *id == s.id))
        .cloned()
        .collect();
    let test_tags: Vec<Tag> = tags
        .iter()
        .filter(|t| {
            !is_law_file(&t.file) && tried.contains(&(t.spec.clone(), t.requirement.clone()))
        })
        .cloned()
        .collect();
    let without = check::check(&other, &chosen, specs, &test_tags, runner);
    for s in &without.specs {
        for r in &s.requirements {
            if r.status == Status::Pass && tried.contains(&(s.id.clone(), r.id.clone())) {
                out.hollow.push(Hollow {
                    spec: s.id.clone(),
                    path: s.path.clone(),
                    requirement: r.id.clone(),
                    line: r.line,
                    text: r.text.clone(),
                });
            }
        }
    }
    Ok(out)
}

pub fn render(s: &Strict) -> String {
    let mut out = String::new();
    for h in &s.hollow {
        out.push_str(&format!(
            "! {}.{}  passes without the change: check that its tests test it  ({})\n",
            h.spec, h.requirement, h.text
        ));
    }
    if s.code.is_empty() {
        out.push_str(&format!("strict: no code changed since {}", s.base));
    } else {
        out.push_str(&format!(
            "strict: {} of {} changed requirements fail without the {} changed code files",
            s.tried.len() - s.hollow.len(),
            s.tried.len(),
            s.code.len()
        ));
    }
    out
}

pub fn annotations(s: &Strict) -> Vec<String> {
    s.hollow
        .iter()
        .map(|h| {
            format!(
                "::warning file={},line={},title={}.{} passes without the change::Its tests still pass with the code as it was at {}: check that they test it, unless it keeps behaviour that was already there. {}",
                h.path.replace(',', "%2C").replace(':', "%3A"),
                h.line,
                h.spec,
                h.requirement,
                s.base,
                h.text.replace('%', "%25").replace('\n', "%0A")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::tests::Fake;

    // spec: strict.R1, strict.R2
    #[test]
    fn a_requirement_whose_tests_pass_without_the_change_is_hollow() {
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
        std::fs::write(root.join("specs/login.md"), "# Login\n- R1: a\n").unwrap();
        std::fs::write(root.join("lib.rs"), "old\n").unwrap();
        std::fs::write(root.join("a.rs"), "// spec: login.R1\nfn old_check() {}\n").unwrap();
        std::fs::write(
            root.join("b.rs"),
            "// spec: login.R1\nfn untouched_check() {}\n",
        )
        .unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "base"]);
        run(&["switch", "-qc", "work"]);
        // The change: new code, a spec with R2 and R3, and their tests (not committed). R1
        // held before the change and is unchanged, so it is not tried though its file changed.
        std::fs::write(root.join("lib.rs"), "fixed\n").unwrap();
        std::fs::write(
            root.join("specs/login.md"),
            "# Login\n- R1: a\n- R2: b\n- R3: c\n",
        )
        .unwrap();
        let src = "// spec: login.R1\nfn old_check() {}\n// spec: login.R2\nfn real_check() {}\n// spec: login.R3\nfn hollow_check() {}\n";
        std::fs::write(root.join("a.rs"), src).unwrap();

        let specs = crate::spec::load_all(root).unwrap();
        let tags = crate::tags::scan(root);
        let mut runner = Fake::new(vec![]);
        runner.needs = vec![("real_check", "lib.rs", "fixed")];
        let report = check::check(root, &specs, &specs, &tags, &runner);
        assert_eq!(report.passed, 3);
        let s = strict(root, "main", &specs, &tags, &report, &runner).unwrap();
        assert_eq!(s.code, ["lib.rs"]);
        assert_eq!(s.tried, ["login.R2", "login.R3"]);
        assert_eq!(s.hollow.len(), 1);
        assert_eq!(s.hollow[0].requirement, "R3");
        let text = render(&s);
        assert!(
            text.contains("! login.R3  passes without the change: check that its tests test it"),
            "{text}"
        );
        assert!(
            annotations(&s)[0]
                .starts_with("::warning file=specs/login.md,line=4,title=login.R3 passes"),
            "{:?}",
            annotations(&s)
        );
        assert!(
            text.ends_with(
                "strict: 1 of 2 changed requirements fail without the 1 changed code files"
            ),
            "{text}"
        );
        assert_eq!(annotations(&s).len(), 1);
        // The working tree is untouched and the worktree is gone.
        assert_eq!(
            std::fs::read_to_string(root.join("lib.rs")).unwrap(),
            "fixed\n"
        );
        let list = Command::new("git")
            .args(["worktree", "list"])
            .current_dir(root)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&list.stdout).lines().count(), 1);
    }

    // spec: strict.R3
    #[test]
    fn with_no_code_changed_nothing_is_tried() {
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
        std::fs::write(root.join("specs/login.md"), "# Login\n- R1: a\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "base"]);
        std::fs::write(root.join("a.rs"), "// spec: login.R1\nfn t() {}\n").unwrap();
        let specs = crate::spec::load_all(root).unwrap();
        let tags = crate::tags::scan(root);
        let runner = Fake::new(vec![]);
        let report = check::check(root, &specs, &specs, &tags, &runner);
        let s = strict(root, "main", &specs, &tags, &report, &runner).unwrap();
        assert!(s.code.is_empty() && s.hollow.is_empty());
        assert_eq!(render(&s), "strict: no code changed since main");
    }
}
