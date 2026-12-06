//! `specos check`: run the tests linked to each requirement and say which requirements hold.
//! A requirement may also be linked to a Bend law; see [`crate::bend`].

use crate::bend::{self, LawState};
use crate::spec::Spec;
use crate::tags::Tag;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

/// One run of the test at `file:line`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TestRun {
    pub passed: bool,
    pub summary: String,
    pub failures: Vec<Failure>,
    pub note: String,
    /// Set when the test could not be run at all (runner missing, bad answer).
    pub error: Option<String>,
    /// Set for a Bend law instead of a test.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub law: Option<LawState>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Failure {
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub message: String,
}

/// Runs one test. The real one calls `codeos test`; tests use a fake.
pub trait Runner: Sync {
    fn run(&self, root: &Path, file: &str, line: usize) -> TestRun;

    /// What `bend PROOF.bend --check-only` prints in the folder `dir`.
    fn bend(&self, root: &Path, dir: &str) -> Result<String, String> {
        bend::run(root, dir)
    }
}

pub struct Codeos;

/// A failure as `codeos test --json` gives it: `message` is a list of lines.
#[derive(Deserialize)]
struct CodeosFailure {
    #[serde(default)]
    place: String,
    #[serde(default)]
    message: Value,
}

/// What `codeos test --json` prints.
#[derive(Deserialize)]
struct CodeosAnswer {
    #[serde(default)]
    ok: Option<bool>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    passed: bool,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    failures: Vec<CodeosFailure>,
    #[serde(default)]
    note: Option<String>,
}

pub const CODEOS_MISSING: &str =
    "codeos not found: install CodeOS (github.com/feryadialoi/codeos), it runs the tests";

impl Runner for Codeos {
    fn run(&self, root: &Path, file: &str, line: usize) -> TestRun {
        let out = Command::new("codeos")
            .args(["test", &format!("{file}:{line}"), "--json"])
            .current_dir(root)
            .output();
        let out = match out {
            Ok(out) => out,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return TestRun::error(CODEOS_MISSING);
            }
            Err(e) => return TestRun::error(&format!("codeos test: {e}")),
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        parse_codeos(&stdout).unwrap_or_else(|| {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let text = if stderr.trim().is_empty() {
                stdout
            } else {
                stderr
            };
            TestRun::error(&format!("codeos test gave no answer: {}", text.trim()))
        })
    }
}

/// Reads what `codeos test --json` printed; None when it is not its JSON.
fn parse_codeos(stdout: &str) -> Option<TestRun> {
    let a = serde_json::from_str::<CodeosAnswer>(stdout.trim()).ok()?;
    if a.ok == Some(false) {
        return Some(TestRun::error(
            &a.error.unwrap_or_else(|| "codeos test failed".into()),
        ));
    }
    Some(TestRun {
        passed: a.passed,
        summary: a.summary,
        failures: a
            .failures
            .into_iter()
            .map(|f| Failure {
                place: f.place,
                message: match f.message {
                    Value::String(s) => s,
                    Value::Array(lines) => lines
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    _ => String::new(),
                },
            })
            .collect(),
        note: a.note.unwrap_or_default(),
        error: None,
        law: None,
    })
}

impl TestRun {
    pub fn error(message: &str) -> Self {
        TestRun {
            error: Some(message.to_string()),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Fail,
    NoTest,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkedTest {
    pub file: String,
    pub line: usize,
    pub name: Option<String>,
    pub run: TestRun,
}

impl LinkedTest {
    fn label(&self) -> String {
        match &self.name {
            Some(n) => format!("{n}  {}:{}", self.file, self.line),
            None => format!("{}:{}", self.file, self.line),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RequirementReport {
    pub id: String,
    pub text: String,
    pub status: Status,
    pub tests: Vec<LinkedTest>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecReport {
    pub id: String,
    pub path: String,
    pub title: String,
    pub passed: usize,
    pub total: usize,
    pub requirements: Vec<RequirementReport>,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub ok: bool,
    pub passed: usize,
    pub total: usize,
    pub specs: Vec<SpecReport>,
    /// Tags that name a spec or requirement that does not exist.
    pub unknown_tags: Vec<Tag>,
}

impl Report {
    /// Why a test or law could not run, when the program behind it (CodeOS, Bend) is not
    /// installed.
    pub fn runner_missing(&self) -> Option<&'static str> {
        let errors: Vec<&str> = self
            .specs
            .iter()
            .flat_map(|s| &s.requirements)
            .flat_map(|r| &r.tests)
            .filter_map(|t| t.run.error.as_deref())
            .collect();
        [CODEOS_MISSING, bend::BEND_MISSING]
            .into_iter()
            .find(|m| errors.contains(m))
    }
}

/// Tags that point at no known spec or requirement.
pub fn unknown_tags(specs: &[Spec], tags: &[Tag]) -> Vec<Tag> {
    tags.iter()
        .filter(|t| {
            !specs
                .iter()
                .any(|s| s.id == t.spec && s.requirement(&t.requirement).is_some())
        })
        .cloned()
        .collect()
}

/// Runs every test linked to `specs` (each `file:line` once, a few at a time) and builds the
/// report. Unknown tags are only those that name one of `specs`, or no spec at all.
pub fn check(
    root: &Path,
    specs: &[Spec],
    all_specs: &[Spec],
    tags: &[Tag],
    runner: &dyn Runner,
) -> Report {
    let wanted: Vec<&Tag> = tags
        .iter()
        .filter(|t| specs.iter().any(|s| s.id == t.spec))
        .collect();
    let (laws, tests): (Vec<&Tag>, Vec<&Tag>) = wanted.iter().partition(|t| is_law(t));

    let mut places: Vec<(String, usize)> = tests
        .iter()
        .map(|t| (t.file.clone(), t.test_line))
        .collect();
    places.sort();
    places.dedup();
    let runs = std::thread::scope(|s| {
        let proofs = s.spawn(|| prove_all(root, &laws, runner));
        let mut runs = run_all(root, &places, runner);
        runs.extend(proofs.join().expect("the Bend thread does not panic"));
        runs
    });

    let mut reports = Vec::new();
    for spec in specs {
        let mut reqs = Vec::new();
        for req in &spec.requirements {
            let tests: Vec<LinkedTest> = wanted
                .iter()
                .filter(|t| t.spec == spec.id && t.requirement == req.id)
                .map(|t| LinkedTest {
                    file: t.file.clone(),
                    line: t.test_line,
                    name: t.test_name.clone(),
                    run: runs[&(t.file.clone(), t.test_line)].clone(),
                })
                .collect();
            let status = if tests.is_empty() {
                Status::NoTest
            } else if tests.iter().all(|t| t.run.passed) {
                Status::Pass
            } else {
                Status::Fail
            };
            reqs.push(RequirementReport {
                id: req.id.clone(),
                text: req.text.clone(),
                status,
                tests,
            });
        }
        let passed = reqs.iter().filter(|r| r.status == Status::Pass).count();
        let mut problems = spec.problems.clone();
        problems.extend(misplaced_laws(spec, &laws));
        reports.push(SpecReport {
            id: spec.id.clone(),
            path: spec.path.clone(),
            title: spec.title.clone(),
            passed,
            total: reqs.len(),
            requirements: reqs,
            problems,
        });
    }

    let unknown: Vec<Tag> = unknown_tags(all_specs, tags)
        .into_iter()
        .filter(|t| {
            specs.iter().any(|s| s.id == t.spec) || !all_specs.iter().any(|s| s.id == t.spec)
        })
        .collect();
    let passed = reports.iter().map(|r| r.passed).sum();
    let total = reports.iter().map(|r| r.total).sum();
    Report {
        ok: passed == total && unknown.is_empty() && reports.iter().all(|r| r.problems.is_empty()),
        passed,
        total,
        specs: reports,
        unknown_tags: unknown,
    }
}

fn is_law(tag: &Tag) -> bool {
    tag.file == bend::LAWS_FILE || tag.file.ends_with(&format!("/{}", bend::LAWS_FILE))
}

fn folder(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// A law under `bend/<other>/` tagged with this spec: `bend/<spec>/` is where it belongs, so
/// the spec's name finds its laws.
fn misplaced_laws(spec: &Spec, laws: &[&Tag]) -> Vec<String> {
    let home = format!("bend/{}", spec.id);
    laws.iter()
        .filter(|t| t.spec == spec.id && t.file.starts_with("bend/") && folder(&t.file) != home)
        .map(|t| {
            format!(
                "{}:{}: a law for {}.{} sits in {}/; move it to {home}/",
                t.file,
                t.tag_line,
                t.spec,
                t.requirement,
                folder(&t.file)
            )
        })
        .collect()
}

/// Checks the laws behind `laws`: Bend runs once per folder holding a LAWS.bend.
fn prove_all(
    root: &Path,
    laws: &[&Tag],
    runner: &dyn Runner,
) -> BTreeMap<(String, usize), TestRun> {
    let mut by_folder: BTreeMap<&str, Vec<&Tag>> = BTreeMap::new();
    for tag in laws {
        by_folder.entry(folder(&tag.file)).or_default().push(tag);
    }
    let mut runs = BTreeMap::new();
    for (dir, tags) in by_folder {
        let mut names: Vec<String> = tags.iter().filter_map(|t| t.test_name.clone()).collect();
        names.sort();
        names.dedup();
        let proof = std::fs::read_to_string(root.join(dir).join(bend::PROOF_FILE)).ok();
        let output = match proof {
            Some(_) => runner.bend(root, dir),
            None => Ok(String::new()),
        };
        let results = output.map(|out| bend::results(&names, proof.as_deref(), &out));
        for tag in tags {
            let run = match (&results, &tag.test_name) {
                (_, None) => TestRun {
                    law: Some(LawState::NotChecked),
                    ..TestRun::error("this tag is not above a `law <name>:` line")
                },
                (Err(e), Some(_)) => TestRun {
                    law: Some(LawState::NotChecked),
                    ..TestRun::error(e)
                },
                (Ok(results), Some(name)) => {
                    let r = &results[name];
                    TestRun {
                        passed: r.state == LawState::Holds,
                        summary: r.state.word().to_string(),
                        note: r.message.clone(),
                        law: Some(r.state),
                        ..Default::default()
                    }
                }
            };
            runs.insert((tag.file.clone(), tag.test_line), run);
        }
    }
    runs
}

fn run_all(
    root: &Path,
    places: &[(String, usize)],
    runner: &dyn Runner,
) -> BTreeMap<(String, usize), TestRun> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().min(4))
        .unwrap_or(2)
        .min(places.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((file, line)) = places.get(i) else {
                        break;
                    };
                    let run = runner.run(root, file, *line);
                    results.lock().unwrap().insert((file.clone(), *line), run);
                }
            });
        }
    });
    results.into_inner().unwrap()
}

/// The report as text for a person or an agent.
pub fn render(report: &Report) -> String {
    let mut out = String::new();
    for spec in &report.specs {
        let _ = writeln!(
            out,
            "{}  {}  {}/{}",
            spec.path, spec.title, spec.passed, spec.total
        );
        for req in &spec.requirements {
            let mark = match req.status {
                Status::Pass => "✓",
                Status::Fail => "✗",
                Status::NoTest => "·",
            };
            if req.tests.is_empty() {
                let _ = writeln!(out, "  {mark} {}  no test  ({})", req.id, req.text);
                continue;
            }
            for (i, test) in req.tests.iter().enumerate() {
                let id = if i == 0 { req.id.as_str() } else { "" };
                // Each line shows its own result; the requirement passes when all do.
                let mark = if test.run.passed { "✓" } else { "✗" };
                if let Some(state) = test.run.law {
                    let _ = writeln!(
                        out,
                        "  {mark} {id:<3} law {}  {}",
                        test.label(),
                        state.word()
                    );
                    let why = test.run.error.as_deref().unwrap_or(&test.run.note);
                    for line in why.lines().filter(|l| !l.trim().is_empty()).take(4) {
                        let _ = writeln!(out, "        {line}");
                    }
                    continue;
                }
                let state = if test.run.passed { "" } else { "  FAIL" };
                let _ = writeln!(out, "  {mark} {id:<3} {}{state}", test.label());
                if let Some(err) = &test.run.error {
                    let _ = writeln!(out, "        {err}");
                }
                for f in test.run.failures.iter().take(3) {
                    let msg = f.message.lines().next().unwrap_or("");
                    let _ = writeln!(out, "        {}  {msg}", f.place);
                }
                if !test.run.passed && test.run.error.is_none() && test.run.failures.is_empty() {
                    let why = if test.run.note.is_empty() {
                        &test.run.summary
                    } else {
                        &test.run.note
                    };
                    let _ = writeln!(out, "        {why}");
                }
            }
        }
        for p in &spec.problems {
            let _ = writeln!(out, "  ! {p}");
        }
    }
    for t in &report.unknown_tags {
        let _ = writeln!(
            out,
            "! {}:{}  spec: {}.{} names no requirement",
            t.file, t.tag_line, t.spec, t.requirement
        );
    }
    let _ = write!(
        out,
        "{} of {} requirements pass",
        report.passed, report.total
    );
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::spec::parse;
    use crate::tags::scan_text;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// Passes or fails tests by name; counts how often each place ran. Bend answers with
    /// `bend_output`, or is missing when it is None.
    pub struct Fake {
        pub failing: Vec<&'static str>,
        pub calls: Mutex<HashMap<(String, usize), usize>>,
        pub bend_output: Option<String>,
        pub bend_calls: Mutex<Vec<String>>,
    }

    impl Fake {
        pub fn new(failing: Vec<&'static str>) -> Self {
            Fake {
                failing,
                calls: Mutex::new(HashMap::new()),
                bend_output: None,
                bend_calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl Runner for Fake {
        fn bend(&self, _root: &Path, dir: &str) -> Result<String, String> {
            self.bend_calls.lock().unwrap().push(dir.to_string());
            self.bend_output
                .clone()
                .ok_or(bend::BEND_MISSING.to_string())
        }

        fn run(&self, root: &Path, file: &str, line: usize) -> TestRun {
            *self
                .calls
                .lock()
                .unwrap()
                .entry((file.into(), line))
                .or_default() += 1;
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
            let src = text.lines().nth(line - 1).unwrap_or("");
            let passed = !self.failing.iter().any(|n| src.contains(n));
            TestRun {
                passed,
                summary: if passed {
                    "PASSED".into()
                } else {
                    "FAILED".into()
                },
                failures: if passed {
                    vec![]
                } else {
                    vec![Failure {
                        place: format!("{file}:{line}"),
                        message: "boom".into(),
                    }]
                },
                ..Default::default()
            }
        }
    }

    fn setup() -> (tempfile::TempDir, Vec<Spec>, Vec<Tag>) {
        let dir = tempfile::tempdir().unwrap();
        let src = "// spec: login.R1\nfn wrong_password() {}\n// spec: login.R2, login.R1\nfn lockout() {}\n// spec: login.R9\nfn stray() {}\n";
        std::fs::write(dir.path().join("a.rs"), src).unwrap();
        let spec = parse(
            "login",
            "specs/login.md",
            "# Login\n- R1: a\n- R2: b\n- R3: c\n",
        );
        let tags = scan_text("a.rs", src);
        (dir, vec![spec], tags)
    }

    // spec: check.R1
    #[test]
    fn each_requirement_gets_pass_fail_or_no_test() {
        let (dir, specs, tags) = setup();
        let runner = Fake::new(vec!["lockout"]);
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        let statuses: Vec<_> = report.specs[0]
            .requirements
            .iter()
            .map(|r| r.status)
            .collect();
        assert_eq!(statuses, [Status::Fail, Status::Fail, Status::NoTest]);
        assert!(!report.ok);
        assert_eq!(report.passed, 0);
        assert_eq!(report.total, 3);
    }

    // spec: check.R2
    #[test]
    fn a_test_linked_twice_runs_once() {
        let (dir, specs, tags) = setup();
        let runner = Fake::new(vec![]);
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert_eq!(runner.calls.lock().unwrap()[&("a.rs".to_string(), 4)], 1);
        assert_eq!(report.specs[0].requirements[0].status, Status::Pass);
        assert_eq!(report.specs[0].requirements[0].tests.len(), 2);
    }

    fn bend_project() -> (tempfile::TempDir, Vec<Spec>) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("bend/feed")).unwrap();
        std::fs::write(
            root.join("bend/feed/LAWS.bend"),
            "import ./model.bend as F\n\n# spec: feed.R1\nlaw limit_zero:\n  x\n\n\
             # spec: feed.R1\nlaw limit_empty:\n  x\n\n# spec: posts.R1\nlaw stray:\n  x\n",
        )
        .unwrap();
        std::fs::write(
            root.join("bend/feed/PROOF.bend"),
            "import ./LAWS.bend as Laws\n\ndef Laws.limit_zero(xs):\n  {==}\n\n\
             def Laws.limit_empty(n):\n  {==}\n\ndef Laws.stray(n):\n  {==}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("feed_test.go"),
            "// spec: feed.R1\nfunc TestLimit() {}\n",
        )
        .unwrap();
        let specs = vec![
            parse("feed", "specs/feed.md", "# Feed\n- R1: a\n"),
            parse("posts", "specs/posts.md", "# Posts\n- R1: a\n"),
        ];
        (dir, specs)
    }

    // spec: bend.R1
    #[test]
    fn laws_run_once_per_folder_and_count_like_tests() {
        let (dir, specs) = bend_project();
        let tags = crate::tags::scan(dir.path());
        let mut runner = Fake::new(vec![]);
        runner.bend_output = Some("ALL PROOFS CHECK\n".into());
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert_eq!(*runner.bend_calls.lock().unwrap(), ["bend/feed"]);
        let r1 = &report.specs[0].requirements[0];
        assert_eq!(r1.status, Status::Pass);
        assert_eq!(r1.tests.len(), 3);
        let text = render(&report);
        assert!(
            text.contains("✓ R1  law limit_zero  bend/feed/LAWS.bend:4  holds"),
            "{text}"
        );

        // A law that does not hold fails the requirement, even with its test passing.
        runner.bend_output = Some(
            "SOME PROOFS FAIL\nError:\n- expected : a\n- observed : b\nLocation: Laws.limit_empty\n"
                .into(),
        );
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert_eq!(report.specs[0].requirements[0].status, Status::Fail);
        let text = render(&report);
        assert!(
            text.contains("law limit_empty  bend/feed/LAWS.bend:8  broken"),
            "{text}"
        );
        assert!(text.contains("        - expected : a"), "{text}");

        // Without Bend the laws are not checked, and the report says Bend is missing.
        runner.bend_output = None;
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert_eq!(report.runner_missing(), Some(bend::BEND_MISSING));
    }

    // spec: bend.R6
    #[test]
    fn a_law_in_another_specs_folder_is_a_problem() {
        let (dir, specs) = bend_project();
        let tags = crate::tags::scan(dir.path());
        let mut runner = Fake::new(vec![]);
        runner.bend_output = Some("ALL PROOFS CHECK\n".into());
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert!(report.specs[0].problems.is_empty());
        assert_eq!(
            report.specs[1].problems,
            [
                "bend/feed/LAWS.bend:11: a law for posts.R1 sits in bend/feed/; move it to bend/posts/"
            ]
        );
        assert!(!report.ok);
    }

    #[test]
    fn reads_codeos_json() {
        let out = r#"{"ok":true,"passed":false,"label":"TestA","note":null,"summary":"FAIL","failures":[{"place":"a_test.go:8","message":["want 401, got 403","more"]}]}"#;
        let run = parse_codeos(out).unwrap();
        assert!(!run.passed);
        assert_eq!(run.failures[0].place, "a_test.go:8");
        assert_eq!(run.failures[0].message, "want 401, got 403\nmore");
        let run = parse_codeos(r#"{"ok":false,"error":"no such file"}"#).unwrap();
        assert_eq!(run.error.as_deref(), Some("no such file"));
        assert!(parse_codeos("panic").is_none());
    }

    // spec: check.R3
    #[test]
    fn a_tag_naming_no_requirement_is_reported() {
        let (dir, specs, tags) = setup();
        let report = check(dir.path(), &specs, &specs, &tags, &Fake::new(vec![]));
        assert_eq!(report.unknown_tags.len(), 1);
        assert_eq!(report.unknown_tags[0].requirement, "R9");
        let text = render(&report);
        assert!(
            text.contains("! a.rs:5  spec: login.R9 names no requirement"),
            "{text}"
        );
        assert!(text.contains("· R3  no test  (c)"), "{text}");
        assert!(text.ends_with("2 of 3 requirements pass"), "{text}");
    }
}
