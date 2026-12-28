mod bend;
mod cache;
mod check;
mod diagram;
mod diff;
mod hook;
mod lint;
mod mcp;
mod migrate;
mod report;
mod session;
mod snapshot;
mod spec;
mod strict;
mod tags;
mod update;
mod uses;

use anyhow::{Context, Result, bail};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = match option_env!("SPECOS_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

const HELP: &str = "SpecOS: specs for coding agents

Usage:
  specos new <name>                 Create specs/<name>.md to fill in
  specos list [--json]              The specs and how many requirements each has
  specos show <spec> [--json]       A spec's requirements and the tests linked to each
  specos check [<spec>...] [--json] Run the linked tests; exit 0 when every requirement passes
      --json-out <file>             Also write the JSON report to <file>
      --summary <file>              Also append a Markdown summary (GitHub: $GITHUB_STEP_SUMMARY)
      --html <file>                 Also write the traceability page
      --annotate                    Also print GitHub annotations on what needs work
      --strict [--base <ref>]       Also run each requirement new since <ref> (default main)
                                    with the changed code as it was there, and warn when its
                                    tests still pass
  specos lint [<spec>...] [--json] Requirements a test cannot prove as written, and diagrams or
                                    API blocks that are not drawn right; exit 1 on any
      --annotate                    Also print them as GitHub warnings
  specos diff [--base <ref>] [--json] Requirements and laws added, changed or removed since
                                    <ref> (default main); exit 1 when one was removed or a
                                    law restated
      --allow-removals              Report those, but exit 0 (after review)
      --summary <file>, --annotate  As for check
  specos migrate [<spec>...] [--dry-run]
                                    Rewrite old ids (R3, S1, F1, I1, A1) to new ones
                                    (R-003, ST-001, FL-001, IN-001, API-001) in the specs,
                                    their tags and LAWS.bend
  specos hook                       Claude Code hooks (SessionStart, Stop), JSON on stdin
  specos mcp                        MCP server on stdio: spec_read, spec_status
  specos update [--check]           Install the latest release when it is newer

A spec is a markdown file under specs/ with numbered requirements, each with
acceptance criteria indented under it when it has examples:
  - R-001: 5 wrong passwords in a row lock the user.
    Why: stops password guessing.
    - AC-001: Given 5 wrong passwords, when the right one is sent, then 423.
Diagrams and the API in a spec are requirements too, marked with an id:
  ```mermaid  %% ST-001 above a state transition, %% FL-001: name for a sequence
              flow, %% IN-001 above a C4 Rel(...) to another system
  ```openapi  # API-001 after an operation or a response (YAML)
Success criteria (- SC-001: ...) are measured and never block; assumptions
(- AS-001: ...) are listed and never tested. Old ids (R1, S1, F1, I1, A1) and
spec-kit's **FR-001** still work.
A test proves an id when a comment such as `spec: login.R-001` names it,
on the test's line or right above it.
Tests run through `codeos test <file>:<line>` (CodeOS).

Options:
  -h, --help     Show this help
  -V, --version  Show the version";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("specos: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Takes `--name <value>` out of `args`.
fn take_value(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let Some(at) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    if at + 1 >= args.len() {
        bail!("{name} needs a value");
    }
    let value = args.remove(at + 1);
    args.remove(at);
    Ok(Some(value))
}

/// Takes the flag `name` out of `args`; whether it was there.
fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != name);
    args.len() != before
}

/// Where else `specos check` writes its report.
#[derive(Default)]
struct Outputs {
    json_out: Option<String>,
    summary: Option<String>,
    html: Option<String>,
    annotate: bool,
}

impl Outputs {
    fn take(args: &mut Vec<String>) -> Result<Self> {
        Ok(Outputs {
            json_out: take_value(args, "--json-out")?,
            summary: take_value(args, "--summary")?,
            html: take_value(args, "--html")?,
            annotate: take_flag(args, "--annotate"),
        })
    }

    fn write(&self, report: &check::Report) -> Result<()> {
        if let Some(path) = &self.json_out {
            std::fs::write(path, serde_json::to_string_pretty(report)?)
                .with_context(|| format!("writing {path}"))?;
        }
        if let Some(path) = &self.summary {
            use std::io::Write as _;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut f| f.write_all(report::summary(report).as_bytes()))
                .with_context(|| format!("writing {path}"))?;
        }
        if let Some(path) = &self.html {
            std::fs::write(path, report::html(report))
                .with_context(|| format!("writing {path}"))?;
        }
        if self.annotate {
            for line in report::annotations(report) {
                println!("{line}");
            }
            for line in report.strict.iter().flat_map(strict::annotations) {
                println!("{line}");
            }
        }
        Ok(())
    }
}

fn run() -> Result<ExitCode> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let outputs = Outputs::take(&mut args)?;
    let base = take_value(&mut args, "--base")?;
    let allow_removals = take_flag(&mut args, "--allow-removals");
    let strict = take_flag(&mut args, "--strict");
    let dry_run = take_flag(&mut args, "--dry-run");
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    match rest.as_slice() {
        [] | ["-h" | "--help" | "help"] => println!("{HELP}"),
        ["-V" | "--version"] => println!("specos {VERSION}"),
        ["update", opts @ ..] => {
            let opts: Vec<String> = opts.iter().map(|s| s.to_string()).collect();
            return Ok(ExitCode::from(update::cli(&opts, VERSION) as u8));
        }
        ["hook"] => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input)?;
            if let Some(out) = hook::handle(&input, &check::Codeos, &hook::state_dir()) {
                println!("{out}");
            }
        }
        ["mcp"] => mcp::serve(&check::Codeos)?,
        ["new", name] => new_spec(name)?,
        ["list"] => {
            let specs = spec::load_all(&root()?)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&specs)?);
            } else {
                println!("{}", mcp::list(&specs));
            }
        }
        ["show", name] => {
            let root = root()?;
            let specs = spec::load_all(&root)?;
            let spec = mcp::find(&specs, &spec::normalize_id(name))?;
            let all_tags = tags::scan(&root);
            if json {
                let linked: Vec<_> = all_tags.iter().filter(|t| t.spec == spec.id).collect();
                let out = serde_json::json!({"spec": spec, "tests": linked});
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("{}", mcp::describe(&root, spec, &all_tags));
            }
        }
        ["diff"] => {
            let base = base.as_deref().unwrap_or("main");
            let d = diff::diff(&root()?, base)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&d)?);
            } else {
                println!("{}", diff::render(&d, allow_removals));
            }
            if let Some(path) = &outputs.summary {
                use std::io::Write as _;
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .and_then(|mut f| f.write_all(diff::summary(&d).as_bytes()))
                    .with_context(|| format!("writing {path}"))?;
            }
            if outputs.annotate {
                for line in diff::annotations(&d, allow_removals) {
                    println!("{line}");
                }
            }
            if d.weakened() && !allow_removals {
                return Ok(ExitCode::from(1));
            }
        }
        ["migrate", names @ ..] => {
            let root = root()?;
            let specs = spec::load_all(&root)?;
            let chosen = choose(&specs, names)?;
            let rewrites = migrate::plan(&chosen, &tags::scan(&root))?;
            if !dry_run {
                migrate::apply(&root, &rewrites)?;
            }
            println!("{}", migrate::render(&rewrites, dry_run));
        }
        ["lint", names @ ..] => {
            let specs = spec::load_all(&root()?)?;
            let chosen = choose(&specs, names)?;
            let findings = lint::lint(&chosen);
            if json {
                println!("{}", serde_json::to_string_pretty(&findings)?);
            } else {
                println!("{}", lint::render(&findings));
            }
            if outputs.annotate {
                for line in lint::annotations(&findings) {
                    println!("{line}");
                }
            }
            if !findings.is_empty() {
                return Ok(ExitCode::from(1));
            }
        }
        ["check", names @ ..] => {
            let root = root()?;
            let specs = spec::load_all(&root)?;
            let chosen = choose(&specs, names)?;
            if chosen.is_empty() {
                println!("{}", mcp::list(&specs));
                return Ok(ExitCode::SUCCESS);
            }
            let all_tags = tags::scan(&root);
            let mut report = check::check(&root, &chosen, &specs, &all_tags, &check::Codeos);
            if strict {
                // The worktree builds into the project's own target folder, not a fresh one.
                if std::env::var_os("CARGO_TARGET_DIR").is_none() && root.join("target").is_dir() {
                    // SAFETY: no other thread is running yet.
                    unsafe { std::env::set_var("CARGO_TARGET_DIR", root.join("target")) };
                }
                let base = base.as_deref().unwrap_or("main");
                let s = strict::strict(&root, base, &specs, &all_tags, &report, &check::Codeos)?;
                report.strict = Some(s);
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{}", check::render(&report));
                if let Some(s) = &report.strict {
                    println!("{}", strict::render(s));
                }
            }
            outputs.write(&report)?;
            if !report.ok {
                return Ok(ExitCode::from(1));
            }
        }
        _ => bail!("unknown command: {} (see specos --help)", rest.join(" ")),
    }
    Ok(ExitCode::SUCCESS)
}

/// The specs named, or all of them when none is.
fn choose(specs: &[spec::Spec], names: &[&str]) -> Result<Vec<spec::Spec>> {
    if names.is_empty() {
        return Ok(specs.to_vec());
    }
    names
        .iter()
        .map(|n| mcp::find(specs, &spec::normalize_id(n)).cloned())
        .collect()
}

fn root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    spec::find_root(&cwd).with_context(|| {
        format!(
            "no specs/ folder at or above {}; create one with `specos new <name>`",
            cwd.display()
        )
    })
}

fn new_spec(name: &str) -> Result<()> {
    let id = spec::normalize_id(name);
    let root = spec::find_root(&std::env::current_dir()?).unwrap_or(std::env::current_dir()?);
    let path = root.join(spec::SPECS_DIR).join(format!("{id}.md"));
    if path.exists() {
        bail!("{} already exists", path.display());
    }
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    let title = id.rsplit('/').next().unwrap_or(&id);
    let mut title_case = title.replace(['-', '_'], " ");
    if let Some(first) = title_case.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    std::fs::write(&path, template(&title_case))?;
    println!("{}", path.display());
    Ok(())
}

/// A new spec: every part a design can have, each with a block that is drawn, then requirements
/// with their acceptance criteria, success criteria and assumptions.
fn template(title: &str) -> String {
    diagram::TEMPLATE.replace("{title}", title)
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: format.R-017, lint.R6
    #[test]
    fn a_new_spec_has_criteria_success_criteria_and_assumptions() {
        let text = template("Login");
        let spec = spec::parse("login", "specs/login.md", &text);
        assert_eq!(spec.title, "Login");
        let ids: Vec<(&str, Option<&str>)> = spec
            .requirements
            .iter()
            .map(|r| (r.id.as_str(), r.parent.as_deref()))
            .collect();
        assert_eq!(
            ids,
            [
                ("IN-001", None),
                ("FL-001", None),
                ("ST-001", None),
                ("ST-002", None),
                ("API-001", None),
                ("API-002", None),
                ("API-003", None),
                ("R-001", None),
                ("AC-001", Some("R-001")),
                ("R-002", None),
            ]
        );
        assert_eq!(spec.success[0].id, "SC-001");
        assert_eq!(spec.assumptions[0].id, "AS-001");
        assert!(spec.problems.is_empty(), "{:?}", spec.problems);
        // Each of the eight blocks is reported until it is filled in or deleted, and has no other
        // problem: an edit that keeps its shape leaves no finding.
        assert_eq!(spec.bad_blocks.len(), 8, "{:?}", spec.bad_blocks);
        let mut filled = text.clone();
        for (from, to) in [
            ("This service", "Login"),
            ("PARENT", "ACCOUNT"),
            ("Question", "Locked"),
            ("event", "sign in"),
            ("First\"", "Ada\""),
        ] {
            filled = filled.replace(from, to);
        }
        let filled = spec::parse("login", "specs/login.md", &filled);
        assert!(filled.bad_blocks.is_empty(), "{:?}", filled.bad_blocks);
        for section in [
            "## Systems",
            "## Deployment",
            "## Data",
            "## Flows",
            "## Decisions",
            "## States",
            "## API",
            "## Requirements",
            "## Success criteria",
            "## Assumptions",
            "Why:",
        ] {
            assert!(text.contains(section), "{section}");
        }
    }

    // spec: report.R4
    #[test]
    fn one_report_goes_to_every_output() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n).display().to_string();
        let mut args: Vec<String> = [
            "check",
            "login",
            "--json-out",
            &at("r.json"),
            "--summary",
            &at("s.md"),
            "--annotate",
            "--html",
            &at("r.html"),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let outputs = Outputs::take(&mut args).unwrap();
        assert_eq!(args, ["check", "login"]);
        assert!(outputs.annotate);
        std::fs::write(at("s.md"), "before\n").unwrap();
        let report = check::Report {
            ok: true,
            passed: 0,
            total: 0,
            specs: vec![],
            unknown_tags: vec![],
            strict: None,
        };
        outputs.write(&report).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(at("r.json")).unwrap()).unwrap();
        assert_eq!(json["ok"], true);
        let md = std::fs::read_to_string(at("s.md")).unwrap();
        assert!(md.starts_with("before\n### ✅ SpecOS"), "{md}");
        assert!(
            std::fs::read_to_string(at("r.html"))
                .unwrap()
                .starts_with("<!DOCTYPE html>")
        );
        assert!(take_value(&mut vec!["--html".into()], "--html").is_err());
    }
}
