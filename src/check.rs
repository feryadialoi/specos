//! `specos check`: run the tests linked to each requirement and say which requirements hold.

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
    /// A test could not run because CodeOS is not installed.
    pub fn runner_missing(&self) -> bool {
        self.specs
            .iter()
            .flat_map(|s| &s.requirements)
            .flat_map(|r| &r.tests)
            .any(|t| t.run.error.as_deref() == Some(CODEOS_MISSING))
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

    let mut places: Vec<(String, usize)> = wanted
        .iter()
        .map(|t| (t.file.clone(), t.test_line))
        .collect();
    places.sort();
    places.dedup();
    let runs = run_all(root, &places, runner);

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
        reports.push(SpecReport {
            id: spec.id.clone(),
            path: spec.path.clone(),
            title: spec.title.clone(),
            passed,
            total: reqs.len(),
            requirements: reqs,
            problems: spec.problems.clone(),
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

    /// Passes or fails tests by name; counts how often each place ran.
    pub struct Fake {
        pub failing: Vec<&'static str>,
        pub calls: Mutex<HashMap<(String, usize), usize>>,
    }

    impl Fake {
        pub fn new(failing: Vec<&'static str>) -> Self {
            Fake {
                failing,
                calls: Mutex::new(HashMap::new()),
            }
        }
    }

    impl Runner for Fake {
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
