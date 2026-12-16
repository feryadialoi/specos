//! `specos check`: run the tests linked to each requirement and say which requirements hold.
//! A requirement may also be linked to a Bend law; see [`crate::bend`].

use crate::bend::{self, LawState};
use crate::cache::PassCache;
use crate::spec::{Kind, Requirement, Spec};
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
    /// The test was skipped or ignored: it ran nothing, so it proves nothing.
    #[serde(default)]
    pub skipped: bool,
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

/// Every test of one file, run at once: the run, and each test's own result where the tool
/// names them (`status` is passed, failed or skipped).
#[derive(Debug, Clone, Default)]
pub struct FileRun {
    pub run: TestRun,
    pub tests: Vec<(String, String)>,
    pub skipped: usize,
}

/// Runs one test. The real one calls `codeos test`; tests use a fake.
pub trait Runner: Sync {
    fn run(&self, root: &Path, file: &str, line: usize) -> TestRun;

    /// Every test in `file` at once; None when this runner cannot.
    fn run_file(&self, _root: &Path, _file: &str) -> Option<FileRun> {
        None
    }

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
    #[serde(default)]
    tests: Vec<CodeosTest>,
    #[serde(default)]
    skipped: usize,
}

#[derive(Deserialize)]
struct CodeosTest {
    name: String,
    status: String,
}

pub const CODEOS_MISSING: &str =
    "codeos not found: install CodeOS (github.com/feryadialoi/codeos), it runs the tests";

impl Codeos {
    /// `codeos test <target> --json`, read.
    fn answer(root: &Path, target: &str) -> FileRun {
        let out = Command::new("codeos")
            .args(["test", target, "--json"])
            .current_dir(root)
            .output();
        let out = match out {
            Ok(out) => out,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return FileRun {
                    run: TestRun::error(CODEOS_MISSING),
                    ..Default::default()
                };
            }
            Err(e) => {
                return FileRun {
                    run: TestRun::error(&format!("codeos test: {e}")),
                    ..Default::default()
                };
            }
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        parse_codeos(&stdout).unwrap_or_else(|| {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let text = if stderr.trim().is_empty() {
                stdout
            } else {
                stderr
            };
            FileRun {
                run: TestRun::error(&format!("codeos test gave no answer: {}", text.trim())),
                ..Default::default()
            }
        })
    }
}

impl Runner for Codeos {
    fn run(&self, root: &Path, file: &str, line: usize) -> TestRun {
        let answer = Codeos::answer(root, &format!("{file}:{line}"));
        let mut run = answer.run;
        // A run where tests were skipped and none passed proved nothing.
        if run.passed && answer.skipped > 0 && !answer.tests.iter().any(|(_, s)| s == "passed") {
            run = TestRun::skipped();
        }
        run
    }

    fn run_file(&self, root: &Path, file: &str) -> Option<FileRun> {
        Some(Codeos::answer(root, file))
    }
}

/// Reads what `codeos test --json` printed; None when it is not its JSON.
fn parse_codeos(stdout: &str) -> Option<FileRun> {
    let a = serde_json::from_str::<CodeosAnswer>(stdout.trim()).ok()?;
    if a.ok == Some(false) {
        return Some(FileRun {
            run: TestRun::error(&a.error.unwrap_or_else(|| "codeos test failed".into())),
            ..Default::default()
        });
    }
    let tests = a.tests.into_iter().map(|t| (t.name, t.status)).collect();
    let run = TestRun {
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
        ..Default::default()
    };
    Some(FileRun {
        run,
        tests,
        skipped: a.skipped,
    })
}

impl TestRun {
    pub fn error(message: &str) -> Self {
        TestRun {
            error: Some(message.to_string()),
            ..Default::default()
        }
    }

    pub fn skipped() -> Self {
        TestRun {
            skipped: true,
            summary: "SKIPPED".into(),
            note: "the test was skipped, so it proves nothing".into(),
            ..Default::default()
        }
    }

    fn passed() -> Self {
        TestRun {
            passed: true,
            summary: "PASSED".into(),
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
    pub kind: Kind,
    pub text: String,
    /// The requirement's line in the spec file.
    pub line: usize,
    pub status: Status,
    pub tests: Vec<LinkedTest>,
    /// For an acceptance criterion: its requirement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// For a requirement with acceptance criteria: those that fail or have no test, each as
    /// `AC-001 fails` or `AC-002 has no test`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unmet: Vec<String>,
}

impl RequirementReport {
    /// `AC-001 (R-003)` for an acceptance criterion, else the id.
    pub fn label(&self) -> String {
        match &self.parent {
            Some(p) => format!("{} ({p})", self.id),
            None => self.id.clone(),
        }
    }
}

/// How a success criterion stands. It never blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    Measured,
    Failing,
    NotMeasured,
}

impl Measure {
    pub fn word(self) -> &'static str {
        match self {
            Measure::Measured => "measured",
            Measure::Failing => "failing",
            Measure::NotMeasured => "not measured",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CriterionReport {
    pub id: String,
    pub text: String,
    pub line: usize,
    pub measure: Measure,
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
    /// Success criteria: shown, never counted in `passed` or `total`.
    #[serde(default)]
    pub success: Vec<CriterionReport>,
    /// Assumptions: listed, with no status.
    #[serde(default)]
    pub assumptions: Vec<Requirement>,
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
    /// With --strict: the requirements tried without the change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strict: Option<crate::strict::Strict>,
}

/// A Bend law and every requirement it proves.
#[derive(Debug, Clone, PartialEq)]
pub struct LawLine {
    pub name: String,
    pub file: String,
    pub line: usize,
    /// `feed.R2` and the like.
    pub requirements: Vec<String>,
    pub holds: bool,
    /// holds, broken, unproven or not checked.
    pub state: String,
}

impl Report {
    /// Every Bend law in the report, once each, in file order.
    pub fn laws(&self) -> Vec<LawLine> {
        let mut laws: Vec<LawLine> = Vec::new();
        for spec in &self.specs {
            for r in &spec.requirements {
                for t in r.tests.iter().filter(|t| t.run.law.is_some()) {
                    let req = format!("{}.{}", spec.id, r.id);
                    if let Some(l) = laws
                        .iter_mut()
                        .find(|l| l.file == t.file && l.line == t.line)
                    {
                        l.requirements.push(req);
                        continue;
                    }
                    laws.push(LawLine {
                        name: t.name.clone().unwrap_or_default(),
                        file: t.file.clone(),
                        line: t.line,
                        requirements: vec![req],
                        holds: t.run.passed,
                        state: t.run.law.map_or("", |s| s.word()).to_string(),
                    });
                }
            }
        }
        laws.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        laws
    }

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

/// Tags that point at no known spec or requirement. A tag naming a success criterion or an
/// assumption names something known.
pub fn unknown_tags(specs: &[Spec], tags: &[Tag]) -> Vec<Tag> {
    tags.iter()
        .filter(|t| {
            !specs.iter().any(|s| {
                s.id == t.spec
                    && (s.requirement(&t.requirement).is_some()
                        || s.success_criterion(&t.requirement).is_some()
                        || s.assumption(&t.requirement).is_some())
            })
        })
        .cloned()
        .collect()
}

/// The status of a test list: fail when one failed, no test when there is none or one was
/// skipped, else pass.
fn status_of(tests: &[LinkedTest]) -> Status {
    if tests.iter().any(|t| !t.run.passed && !t.run.skipped) {
        Status::Fail
    } else if tests.is_empty() || tests.iter().any(|t| t.run.skipped) {
        Status::NoTest
    } else {
        Status::Pass
    }
}

/// A requirement's status with its acceptance criteria: it fails when it or one of them fails,
/// has no test when one of them has none, and passes when its own tests (if any) and every
/// criterion pass. Also gives the criteria that are not met.
fn with_criteria(own: &[LinkedTest], criteria: &[(&str, Status)]) -> (Status, Vec<String>) {
    let unmet: Vec<String> = criteria
        .iter()
        .filter_map(|(id, s)| match s {
            Status::Fail => Some(format!("{id} fails")),
            Status::NoTest => Some(format!("{id} has no test")),
            Status::Pass => None,
        })
        .collect();
    let own = if own.is_empty() {
        Status::Pass
    } else {
        status_of(own)
    };
    let status = if own == Status::Fail || criteria.iter().any(|(_, s)| *s == Status::Fail) {
        Status::Fail
    } else if own == Status::NoTest || criteria.iter().any(|(_, s)| *s == Status::NoTest) {
        Status::NoTest
    } else {
        Status::Pass
    };
    (status, unmet)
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
    check_with(root, specs, all_specs, tags, runner, None)
}

/// [`check`], where a test `cache` holds a pass for is not run again.
pub fn check_with(
    root: &Path,
    specs: &[Spec],
    all_specs: &[Spec],
    tags: &[Tag],
    runner: &dyn Runner,
    cache: Option<&PassCache>,
) -> Report {
    // A tag on an assumption runs nothing: no test proves an assumption.
    let on_assumption = |t: &Tag| {
        specs
            .iter()
            .any(|s| s.id == t.spec && s.assumption(&t.requirement).is_some())
    };
    let wanted: Vec<&Tag> = tags
        .iter()
        .filter(|t| specs.iter().any(|s| s.id == t.spec) && !on_assumption(t))
        .collect();
    let (laws, tests): (Vec<&Tag>, Vec<&Tag>) = wanted.iter().partition(|t| is_law(t));

    let mut places: Vec<Place> = tests
        .iter()
        .map(|t| (t.file.clone(), t.test_line, t.test_name.clone()))
        .collect();
    places.sort();
    places.dedup();
    let runs = std::thread::scope(|s| {
        let proofs = s.spawn(|| prove_all(root, &laws, runner));
        let mut runs = run_all(root, &places, runner, cache);
        runs.extend(proofs.join().expect("the Bend thread does not panic"));
        runs
    });

    let mut reports = Vec::new();
    for spec in specs {
        let linked = |id: &str| -> Vec<LinkedTest> {
            wanted
                .iter()
                .filter(|t| t.spec == spec.id && t.requirement == id)
                .map(|t| LinkedTest {
                    file: t.file.clone(),
                    line: t.test_line,
                    name: t.test_name.clone(),
                    run: runs[&(t.file.clone(), t.test_line)].clone(),
                })
                .collect()
        };
        let mut reqs: Vec<RequirementReport> = spec
            .requirements
            .iter()
            .map(|req| {
                let tests = linked(&req.id);
                RequirementReport {
                    id: req.id.clone(),
                    kind: req.kind,
                    text: req.text.clone(),
                    line: req.line,
                    status: status_of(&tests),
                    tests,
                    parent: req.parent.clone(),
                    why: req.why.clone(),
                    unmet: Vec::new(),
                }
            })
            .collect();
        // A requirement with acceptance criteria stands on them too.
        for i in 0..reqs.len() {
            let criteria: Vec<(&str, Status)> = reqs
                .iter()
                .filter(|c| c.parent.as_deref() == Some(reqs[i].id.as_str()))
                .map(|c| (c.id.as_str(), c.status))
                .collect();
            if criteria.is_empty() {
                continue;
            }
            let (status, unmet) = with_criteria(&reqs[i].tests, &criteria);
            reqs[i].status = status;
            reqs[i].unmet = unmet;
        }
        let success = spec
            .success
            .iter()
            .map(|sc| {
                let tests = linked(&sc.id);
                let measure = match status_of(&tests) {
                    Status::Pass => Measure::Measured,
                    Status::Fail => Measure::Failing,
                    Status::NoTest => Measure::NotMeasured,
                };
                CriterionReport {
                    id: sc.id.clone(),
                    text: sc.text.clone(),
                    line: sc.line,
                    measure,
                    tests,
                }
            })
            .collect();
        let passed = reqs.iter().filter(|r| r.status == Status::Pass).count();
        let mut problems = spec.problems.clone();
        problems.extend(misplaced_laws(spec, &laws));
        problems.extend(
            tags.iter()
                .filter(|t| t.spec == spec.id && spec.assumption(&t.requirement).is_some())
                .map(|t| {
                    format!(
                        "{}:{}: spec: {}.{} names an assumption; no test proves an assumption",
                        t.file, t.tag_line, t.spec, t.requirement
                    )
                }),
        );
        reports.push(SpecReport {
            id: spec.id.clone(),
            path: spec.path.clone(),
            title: spec.title.clone(),
            passed,
            total: reqs.len(),
            requirements: reqs,
            success,
            assumptions: spec.assumptions.clone(),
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
        strict: None,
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

/// A test to run: its file, its line and its name when known.
type Place = (String, usize, Option<String>);

/// Runs every place, a few at a time. A file with several tagged tests runs once, and each
/// test takes its own result from that run; a test the file run cannot answer for (it failed,
/// or the tool names no tests and something was not clean) runs again on its own. A test
/// `cache` holds a pass for is not run, and each test that passes is added to it.
fn run_all(
    root: &Path,
    places: &[Place],
    runner: &dyn Runner,
    cache: Option<&PassCache>,
) -> BTreeMap<(String, usize), TestRun> {
    let mut cached = BTreeMap::new();
    let mut by_file: BTreeMap<&str, Vec<&Place>> = BTreeMap::new();
    for p in places {
        if cache.is_some_and(|c| c.passed(root, &p.0, p.1)) {
            let run = TestRun {
                note: "passed earlier in this session, and nothing changed since".into(),
                ..TestRun::passed()
            };
            cached.insert((p.0.clone(), p.1), run);
            continue;
        }
        by_file.entry(p.0.as_str()).or_default().push(p);
    }
    let jobs: Vec<Vec<&Place>> = by_file.into_values().collect();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().min(4))
        .unwrap_or(2)
        .min(jobs.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else {
                        break;
                    };
                    let whole = match job.as_slice() {
                        [_, _, ..] => runner.run_file(root, &job[0].0),
                        _ => None,
                    };
                    for (file, line, name) in job.iter().copied() {
                        let run = whole
                            .as_ref()
                            .and_then(|w| from_file(w, name.as_deref()))
                            .unwrap_or_else(|| runner.run(root, file, *line));
                        results.lock().unwrap().insert((file.clone(), *line), run);
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    if let Some(cache) = cache {
        for ((file, line), run) in &results {
            if run.passed && !run.skipped && run.error.is_none() {
                cache.record(root, file, *line);
            }
        }
    }
    results.extend(cached);
    results
}

/// One test's result taken from its file's run, or None when the run does not settle it.
fn from_file(whole: &FileRun, name: Option<&str>) -> Option<TestRun> {
    if whole.run.error.is_some() {
        return None;
    }
    if whole.tests.is_empty() {
        // The tool names no tests: a clean run passes them all, anything else is asked again.
        return (whole.run.passed && whole.skipped == 0).then(TestRun::passed);
    }
    let name = name?;
    let suffix = format!("::{name}");
    let hits: Vec<&str> = whole
        .tests
        .iter()
        .filter(|(n, _)| n == name || n.ends_with(&suffix))
        .map(|(_, s)| s.as_str())
        .collect();
    match hits.as_slice() {
        ["passed"] => Some(TestRun::passed()),
        ["skipped"] => Some(TestRun::skipped()),
        _ => None,
    }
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
            // An acceptance criterion sits under its requirement.
            let pad = if req.parent.is_some() { "  " } else { "" };
            let label = req.label();
            let has_criteria = spec
                .requirements
                .iter()
                .any(|c| c.parent.as_deref() == Some(req.id.as_str()));
            if req.tests.is_empty() {
                if has_criteria {
                    let how = if req.unmet.is_empty() {
                        "its acceptance criteria pass".to_string()
                    } else {
                        format!("not met: {}", req.unmet.join(", "))
                    };
                    let _ = writeln!(out, "  {mark} {label}  {how}");
                } else {
                    let _ = writeln!(out, "{pad}  {mark} {label}  no test  ({})", req.text);
                }
                continue;
            }
            // Two spaces at least between the id and the test, and its later tests lined up.
            let w = (label.chars().count() + 1).max(3);
            for (i, test) in req.tests.iter().enumerate() {
                let id = if i == 0 { label.as_str() } else { "" };
                let _ = write!(out, "{pad}");
                // Each line shows its own result; the requirement passes when all do.
                let mark = if test.run.passed { "✓" } else { "✗" };
                if let Some(state) = test.run.law {
                    let _ = writeln!(
                        out,
                        "  {mark} {id:<w$} law {}  {}",
                        test.label(),
                        state.word()
                    );
                    let why = test.run.error.as_deref().unwrap_or(&test.run.note);
                    for line in why.lines().filter(|l| !l.trim().is_empty()).take(4) {
                        let _ = writeln!(out, "        {line}");
                    }
                    continue;
                }
                if test.run.skipped {
                    let _ = writeln!(out, "  · {id:<w$} {}  SKIPPED", test.label());
                    continue;
                }
                let state = if test.run.passed { "" } else { "  FAIL" };
                let _ = writeln!(out, "  {mark} {id:<w$} {}{state}", test.label());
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
            if !req.unmet.is_empty() {
                let _ = writeln!(out, "        not met: {}", req.unmet.join(", "));
            }
        }
        for sc in &spec.success {
            let mark = match sc.measure {
                Measure::Measured => "✓",
                Measure::Failing => "✗",
                Measure::NotMeasured => "·",
            };
            if sc.tests.is_empty() {
                let _ = writeln!(
                    out,
                    "  {mark} {}  not measured, does not block  ({})",
                    sc.id, sc.text
                );
                continue;
            }
            let by: Vec<String> = sc.tests.iter().map(LinkedTest::label).collect();
            let _ = writeln!(
                out,
                "  {mark} {}  {}  {}, does not block",
                sc.id,
                by.join(", "),
                sc.measure.word()
            );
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
    let laws = report.laws();
    if !laws.is_empty() {
        let holding = laws.iter().filter(|l| l.holds).count();
        let _ = writeln!(
            out,
            "\nFormal proofs (Bend): {holding} of {} laws hold",
            laws.len()
        );
        for l in &laws {
            let mark = if l.holds { "✓" } else { "✗" };
            let _ = writeln!(
                out,
                "  {mark} law {}  {}:{}  {}  {}",
                l.name,
                l.file,
                l.line,
                l.requirements.join(", "),
                l.state
            );
        }
        out.push('\n');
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
        /// Tests whose line holds one of these are skipped.
        pub skipping: Vec<&'static str>,
        /// Answer file runs too, naming each `fn` in the file.
        pub by_file: bool,
        /// (test marker, file, text): that test fails unless the file holds the text.
        pub needs: Vec<(&'static str, &'static str, &'static str)>,
        pub file_calls: Mutex<Vec<String>>,
        pub calls: Mutex<HashMap<(String, usize), usize>>,
        pub bend_output: Option<String>,
        pub bend_calls: Mutex<Vec<String>>,
    }

    impl Fake {
        pub fn new(failing: Vec<&'static str>) -> Self {
            Fake {
                failing,
                skipping: Vec::new(),
                by_file: false,
                needs: Vec::new(),
                file_calls: Mutex::new(Vec::new()),
                calls: Mutex::new(HashMap::new()),
                bend_output: None,
                bend_calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl Runner for Fake {
        fn run_file(&self, root: &Path, file: &str) -> Option<FileRun> {
            if !self.by_file {
                return None;
            }
            self.file_calls.lock().unwrap().push(file.to_string());
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
            let tests: Vec<(String, String)> = text
                .lines()
                .filter_map(|l| crate::tags::test_name(l).map(|n| (l, n)))
                .map(|(l, n)| {
                    let status = if self.skipping.iter().any(|s| l.contains(s)) {
                        "skipped"
                    } else if self.failing.iter().any(|s| l.contains(s)) {
                        "failed"
                    } else {
                        "passed"
                    };
                    (format!("tests::{n}"), status.to_string())
                })
                .collect();
            let passed = tests.iter().all(|(_, s)| s == "passed");
            Some(FileRun {
                run: TestRun {
                    passed,
                    ..Default::default()
                },
                tests,
                skipped: 0,
            })
        }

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
            if self.skipping.iter().any(|n| src.contains(n)) {
                return TestRun::skipped();
            }
            let unmet = self.needs.iter().any(|(marker, file, text)| {
                src.contains(marker)
                    && !std::fs::read_to_string(root.join(file))
                        .unwrap_or_default()
                        .contains(text)
            });
            let passed = !unmet && !self.failing.iter().any(|n| src.contains(n));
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
        // The laws are listed again at the end, each once, so they are seen.
        assert!(
            text.contains("\nFormal proofs (Bend): 3 of 3 laws hold\n  ✓ law limit_zero  bend/feed/LAWS.bend:4  feed.R1  holds\n"),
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

    // spec: check.R4
    #[test]
    fn a_skipped_test_proves_nothing() {
        let (dir, specs, tags) = setup();
        let mut runner = Fake::new(vec![]);
        runner.skipping = vec!["wrong_password"];
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        let r1 = &report.specs[0].requirements[0];
        assert_eq!(r1.status, Status::NoTest);
        assert!(r1.tests[0].run.skipped);
        assert!(!report.ok);
        let text = render(&report);
        assert!(
            text.contains("· R1  wrong_password  a.rs:2  SKIPPED"),
            "{text}"
        );

        // A skip read from codeos: skipped tests and none passed.
        let out = r#"{"ok":true,"passed":true,"skipped":1,"tests":[{"name":"TestA","status":"skipped"}]}"#;
        let answer = parse_codeos(out).unwrap();
        assert_eq!(answer.skipped, 1);
        assert_eq!(answer.tests, [("TestA".to_string(), "skipped".to_string())]);
    }

    // spec: check.R5
    #[test]
    fn a_file_runs_once_and_only_unsettled_tests_run_alone() {
        let (dir, specs, tags) = setup();
        let mut runner = Fake::new(vec!["lockout"]);
        runner.by_file = true;
        runner.skipping = vec!["stray"];
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert_eq!(*runner.file_calls.lock().unwrap(), ["a.rs"]);
        let calls = runner.calls.lock().unwrap();
        // wrong_password passed in the file run; only the failing lockout ran again alone.
        assert_eq!(calls.get(&("a.rs".to_string(), 2)), None);
        assert_eq!(calls[&("a.rs".to_string(), 4)], 1);
        drop(calls);
        let r = &report.specs[0].requirements;
        assert!(r[0].tests.iter().any(|t| t.line == 2 && t.run.passed));
        assert_eq!(r[1].status, Status::Fail);

        // A tool that names no tests: a clean file run passes them all.
        let whole = FileRun {
            run: TestRun::passed(),
            ..Default::default()
        };
        assert!(from_file(&whole, Some("x")).unwrap().passed);
        let unclean = FileRun {
            run: TestRun::passed(),
            skipped: 1,
            ..Default::default()
        };
        assert!(from_file(&unclean, Some("x")).is_none());
    }

    /// A login spec in the new format: R-001 with two acceptance criteria, R-002 with one
    /// and its own test, a success criterion and an assumption.
    fn format_project(src: &str) -> (tempfile::TempDir, Vec<Spec>, Vec<Tag>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), src).unwrap();
        let spec = parse(
            "login",
            "specs/login.md",
            "# Login\n\
             - R-001: lock after 5 wrong passwords\n\
             \x20 - AC-001: Given 5 wrong, when right, then 423\n\
             \x20 - AC-002: Given 4 wrong, when right, then 200\n\
             - R-002: sign in\n\
             \x20 - AC-003: Given the right password, then 200\n\
             - SC-001: sign in answers in under 200 ms\n\
             - SC-002: 90% sign in on the first try\n\
             - AS-001: the users table is reused\n",
        );
        let tags = scan_text("a.rs", src);
        (dir, vec![spec], tags)
    }

    const FORMAT_SRC: &str = "// spec: login.AC-001\nfn locked() {}\n// spec: login.R-002\nfn signs_in() {}\n// spec: login.AC-003\nfn right_password() {}\n// spec: login.SC-001\nfn bench_sign_in() {}\n";

    // spec: format.R-006
    #[test]
    fn an_acceptance_criterion_is_checked_like_a_requirement() {
        let (dir, specs, tags) = format_project(FORMAT_SRC);
        let report = check(
            dir.path(),
            &specs,
            &specs,
            &tags,
            &Fake::new(vec!["right_password"]),
        );
        let status = |id: &str| {
            report.specs[0]
                .requirements
                .iter()
                .find(|r| r.id == id)
                .unwrap()
                .status
        };
        assert_eq!(status("AC-001"), Status::Pass);
        assert_eq!(status("AC-002"), Status::NoTest);
        assert_eq!(status("AC-003"), Status::Fail);
        // Requirements and their criteria are counted alike; success criteria are not.
        assert_eq!(report.total, 5);
    }

    // spec: format.R-007
    #[test]
    fn a_requirement_passes_only_when_each_of_its_criteria_does() {
        let (dir, specs, tags) = format_project(FORMAT_SRC);
        let report = check(
            dir.path(),
            &specs,
            &specs,
            &tags,
            &Fake::new(vec!["right_password"]),
        );
        let r = &report.specs[0].requirements;
        // R-001: AC-001 passes, AC-002 has no test.
        assert_eq!(r[0].status, Status::NoTest);
        assert_eq!(r[0].unmet, ["AC-002 has no test"]);
        // R-002: its own test passes, AC-003 fails.
        assert_eq!(r[3].status, Status::Fail);
        assert_eq!(r[3].unmet, ["AC-003 fails"]);
        let text = render(&report);
        assert!(
            text.contains("  · R-001  not met: AC-002 has no test\n"),
            "{text}"
        );
        assert!(text.contains("        not met: AC-003 fails\n"), "{text}");

        // Every criterion passing, and no own test: the requirement passes.
        let src = format!("{FORMAT_SRC}// spec: login.AC-002\nfn four_wrong() {{}}\n");
        let (dir, specs, tags) = format_project(&src);
        let report = check(dir.path(), &specs, &specs, &tags, &Fake::new(vec![]));
        assert_eq!(report.specs[0].requirements[0].status, Status::Pass);
        assert!(report.ok, "{}", render(&report));
        let text = render(&report);
        assert!(
            text.contains("  ✓ R-001  its acceptance criteria pass\n"),
            "{text}"
        );
    }

    // spec: format.R-008
    #[test]
    fn a_criterion_is_shown_under_its_requirement_with_both_ids() {
        let (dir, specs, tags) = format_project(FORMAT_SRC);
        let report = check(dir.path(), &specs, &specs, &tags, &Fake::new(vec![]));
        let text = render(&report);
        let r1 = text.find("R-001").unwrap();
        let ac1 = text
            .find("    ✓ AC-001 (R-001)  locked  a.rs:2\n")
            .expect(&text);
        let ac2 = text
            .find("    · AC-002 (R-001)  no test  (Given 4 wrong, when right, then 200)\n")
            .expect(&text);
        let r2 = text.find("  ✓ R-002  signs_in").expect(&text);
        assert!(r1 < ac1 && ac1 < ac2 && ac2 < r2, "{text}");
    }

    // spec: format.R-010
    #[test]
    fn a_success_criterion_is_measured_and_never_blocks() {
        let src = format!("{FORMAT_SRC}// spec: login.AC-002\nfn four_wrong() {{}}\n");
        let (dir, specs, tags) = format_project(&src);
        let report = check(
            dir.path(),
            &specs,
            &specs,
            &tags,
            &Fake::new(vec!["bench_sign_in"]),
        );
        let sc = &report.specs[0].success;
        assert_eq!(sc[0].measure, Measure::Failing);
        assert_eq!(sc[1].measure, Measure::NotMeasured);
        // A failing success criterion leaves the check passing.
        assert!(report.ok);
        assert_eq!(report.total, 5);
        let text = render(&report);
        assert!(
            text.contains("  ✗ SC-001  bench_sign_in  a.rs:8  failing, does not block\n"),
            "{text}"
        );
        assert!(
            text.contains(
                "  · SC-002  not measured, does not block  (90% sign in on the first try)\n"
            ),
            "{text}"
        );
        let notes = crate::report::annotations(&report);
        assert_eq!(
            notes,
            [
                "::warning file=a.rs,line=8,title=login.SC-001 failing (does not block)::bench_sign_in (a.rs:8): sign in answers in under 200 ms"
            ]
        );

        let report = check(dir.path(), &specs, &specs, &tags, &Fake::new(vec![]));
        assert_eq!(report.specs[0].success[0].measure, Measure::Measured);
    }

    // spec: format.R-011
    #[test]
    fn a_tag_naming_an_assumption_is_a_problem() {
        let src = format!("{FORMAT_SRC}// spec: login.AS-001\nfn reuses_table() {{}}\n");
        let (dir, specs, tags) = format_project(&src);
        let runner = Fake::new(vec![]);
        let report = check(dir.path(), &specs, &specs, &tags, &runner);
        assert!(report.unknown_tags.is_empty());
        assert_eq!(
            report.specs[0].problems,
            ["a.rs:9: spec: login.AS-001 names an assumption; no test proves an assumption"]
        );
        assert!(!report.ok);
        // The tagged test is not run.
        assert!(
            !runner
                .calls
                .lock()
                .unwrap()
                .contains_key(&("a.rs".to_string(), 10))
        );
        assert_eq!(
            report.specs[0].assumptions[0].text,
            "the users table is reused"
        );
    }

    #[test]
    fn reads_codeos_json() {
        let out = r#"{"ok":true,"passed":false,"label":"TestA","note":null,"summary":"FAIL","failures":[{"place":"a_test.go:8","message":["want 401, got 403","more"]}]}"#;
        let run = parse_codeos(out).unwrap().run;
        assert!(!run.passed);
        assert_eq!(run.failures[0].place, "a_test.go:8");
        assert_eq!(run.failures[0].message, "want 401, got 403\nmore");
        let run = parse_codeos(r#"{"ok":false,"error":"no such file"}"#)
            .unwrap()
            .run;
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
