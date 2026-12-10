//! The check's report in other shapes, all from one run: a Markdown summary (the GitHub job
//! summary), GitHub annotations on the lines that need work, and a traceability page in HTML.

use crate::check::{CriterionReport, LinkedTest, Measure, Report, RequirementReport, Status};
use crate::spec::Kind;
use std::fmt::Write as _;

/// What an id marks: a written requirement, an acceptance criterion, a state transition, a
/// flow, an integration, an API operation, a success criterion or an assumption.
pub fn kind(id: &str) -> &'static str {
    Kind::of(id).map_or("requirement", Kind::word)
}

/// A requirement's text, with its reason after it when it has one.
fn with_why(r: &RequirementReport) -> String {
    match &r.why {
        Some(why) => format!("{} (Why: {why})", r.text),
        None => r.text.clone(),
    }
}

fn criterion_mark(sc: &CriterionReport) -> &'static str {
    match sc.measure {
        Measure::Measured => "✓",
        Measure::Failing => "✗",
        Measure::NotMeasured => "·",
    }
}

fn mark(status: Status) -> &'static str {
    match status {
        Status::Pass => "✓",
        Status::Fail => "✗",
        Status::NoTest => "·",
    }
}

fn test_word(t: &LinkedTest) -> &'static str {
    if t.run.law.is_some() {
        if t.run.passed {
            "holds"
        } else {
            "does not hold"
        }
    } else if t.run.skipped {
        "skipped"
    } else if t.run.passed {
        "passed"
    } else {
        "failed"
    }
}

fn proof(t: &LinkedTest) -> String {
    let what = if t.run.law.is_some() { "law " } else { "" };
    match &t.name {
        Some(n) => format!("{what}{n} ({}:{})", t.file, t.line),
        None => format!("{what}{}:{}", t.file, t.line),
    }
}

/// A table cell: one line, no pipes.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// The Markdown summary: the totals, what needs work, then every spec folded.
pub fn summary(report: &Report) -> String {
    let mut out = String::new();
    let head = if report.ok { "✅" } else { "❌" };
    let _ = writeln!(
        out,
        "### {head} SpecOS: {} of {} requirements pass\n",
        report.passed, report.total
    );
    let laws = report.laws();
    if !laws.is_empty() {
        let holding = laws.iter().filter(|l| l.holds).count();
        let _ = writeln!(
            out,
            "#### {} Formal proofs (Bend): {holding} of {} laws hold\n\n| | Law | Proves | Where | Result |\n|---|---|---|---|---|",
            if holding == laws.len() { "✅" } else { "❌" },
            laws.len()
        );
        for l in &laws {
            let _ = writeln!(
                out,
                "| {} | `{}` | {} | {}:{} | {} |",
                if l.holds { "✓" } else { "✗" },
                l.name,
                l.requirements
                    .iter()
                    .map(|r| format!("`{r}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                l.file,
                l.line,
                l.state
            );
        }
        out.push_str("\n#### Requirements\n\n");
    }
    let mut work = Vec::new();
    for spec in &report.specs {
        for r in spec
            .requirements
            .iter()
            .filter(|r| r.status != Status::Pass)
        {
            let mut why: Vec<String> = r
                .tests
                .iter()
                .filter(|t| !t.run.passed && !t.run.skipped)
                .map(|t| format!("{} {}", proof(t), test_word(t)))
                .collect();
            why.extend(r.unmet.iter().cloned());
            if why.is_empty() {
                why.push(if r.tests.iter().any(|t| t.run.skipped) {
                    "its test was skipped".into()
                } else {
                    "no test".into()
                });
            }
            work.push(format!(
                "| {} | `{}.{}` | {} | {} |",
                mark(r.status),
                spec.id,
                r.label(),
                cell(&r.text),
                cell(&why.join(", "))
            ));
        }
        for p in &spec.problems {
            work.push(format!("| ! | `{}` | {} | |", spec.id, cell(p)));
        }
    }
    for t in &report.unknown_tags {
        work.push(format!(
            "| ! | `{}.{}` | tag at {}:{} names no requirement | |",
            t.spec, t.requirement, t.file, t.tag_line
        ));
    }
    if !work.is_empty() {
        out.push_str("| | Requirement | Text | Why |\n|---|---|---|---|\n");
        for w in work {
            out.push_str(&w);
            out.push('\n');
        }
        out.push('\n');
    }
    if let Some(st) = &report.strict {
        let _ = writeln!(
            out,
            "**Strict:** {}\n",
            crate::strict::render(st).replace('\n', "<br>")
        );
    }
    out.push_str("| Spec | Pass | Total |\n|---|---|---|\n");
    for spec in &report.specs {
        let _ = writeln!(
            out,
            "| `{}` {} | {} | {} |",
            spec.id,
            cell(&spec.title),
            spec.passed,
            spec.total
        );
    }
    out.push('\n');
    for spec in &report.specs {
        let _ = writeln!(
            out,
            "<details><summary>{} {}/{}: {}</summary>\n",
            spec.id, spec.passed, spec.total, spec.path
        );
        out.push_str("| | Id | Requirement | Proved by |\n|---|---|---|---|\n");
        for r in &spec.requirements {
            let mut by: Vec<String> = r
                .tests
                .iter()
                .map(|t| format!("{} {}", proof(t), test_word(t)))
                .collect();
            if !r.unmet.is_empty() {
                by.push(format!("not met: {}", r.unmet.join(", ")));
            } else if by.is_empty() && r.status == Status::Pass {
                by.push("its acceptance criteria".into());
            }
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} |",
                mark(r.status),
                r.label(),
                cell(&with_why(r)),
                if by.is_empty() {
                    "no test".into()
                } else {
                    cell(&by.join("<br>"))
                }
            );
        }
        if !spec.success.is_empty() {
            out.push_str("\nSuccess criteria (measured, never blocking):\n\n| | Id | Criterion | Measured by |\n|---|---|---|---|\n");
            for sc in &spec.success {
                let by: Vec<String> = sc
                    .tests
                    .iter()
                    .map(|t| format!("{} {}", proof(t), test_word(t)))
                    .collect();
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} |",
                    criterion_mark(sc),
                    sc.id,
                    cell(&sc.text),
                    if by.is_empty() {
                        sc.measure.word().to_string()
                    } else {
                        cell(&by.join("<br>"))
                    }
                );
            }
        }
        if !spec.assumptions.is_empty() {
            out.push_str("\nAssumptions (taken as true, not tested):\n\n");
            for a in &spec.assumptions {
                let _ = writeln!(out, "- {}: {}", a.id, a.text);
            }
        }
        out.push_str("\n</details>\n\n");
    }
    out
}

/// A GitHub workflow command value: `%`, CR and LF escaped, and in properties `:` and `,` too.
fn escape(s: &str, property: bool) -> String {
    let s = s
        .replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    if property {
        s.replace(':', "%3A").replace(',', "%2C")
    } else {
        s
    }
}

fn annotation(level: &str, file: &str, line: usize, title: &str, message: &str) -> String {
    format!(
        "::{level} file={},line={line},title={}::{}",
        escape(file, true),
        escape(title, true),
        escape(message, false)
    )
}

/// The place a failed test points at: its first failure inside the project, else the test.
fn failure_place(t: &LinkedTest) -> (String, usize) {
    for f in &t.run.failures {
        if let Some((file, line)) = f.place.rsplit_once(':')
            && let Ok(line) = line.parse::<usize>()
        {
            return (file.to_string(), line);
        }
    }
    (t.file.clone(), t.line)
}

fn requirement_annotations(
    spec_id: &str,
    path: &str,
    r: &RequirementReport,
    out: &mut Vec<String>,
) {
    let title = format!("{spec_id}.{}", r.id);
    // A requirement standing on its acceptance criteria: they are annotated themselves.
    if r.tests.is_empty() && (r.status == Status::Pass || !r.unmet.is_empty()) {
        return;
    }
    if r.tests.is_empty() {
        out.push(annotation(
            "error",
            path,
            r.line,
            &format!("{title} has no test"),
            &r.text,
        ));
        return;
    }
    for t in &r.tests {
        if t.run.skipped {
            out.push(annotation(
                "warning",
                &t.file,
                t.line,
                &format!("{title}: test skipped"),
                &format!("{} was skipped, so it proves nothing: {}", proof(t), r.text),
            ));
        } else if !t.run.passed {
            let (file, line) = failure_place(t);
            let why = t
                .run
                .error
                .clone()
                .or_else(|| t.run.failures.first().map(|f| f.message.clone()))
                .unwrap_or_else(|| t.run.note.clone());
            out.push(annotation(
                "error",
                &file,
                line,
                &format!("{title} {}", test_word(t)),
                &format!("{}: {}\n{why}", proof(t), r.text),
            ));
        }
    }
}

/// One GitHub annotation per thing that needs work, on its own line.
pub fn annotations(report: &Report) -> Vec<String> {
    let mut out = Vec::new();
    for spec in &report.specs {
        for r in &spec.requirements {
            requirement_annotations(&spec.id, &spec.path, r, &mut out);
        }
        // A failing success criterion is worth a look, never a failure.
        for sc in spec
            .success
            .iter()
            .filter(|s| s.measure == Measure::Failing)
        {
            for t in sc.tests.iter().filter(|t| !t.run.passed && !t.run.skipped) {
                let (file, line) = failure_place(t);
                out.push(annotation(
                    "warning",
                    &file,
                    line,
                    &format!("{}.{} failing (does not block)", spec.id, sc.id),
                    &format!("{}: {}", proof(t), sc.text),
                ));
            }
        }
        for p in &spec.problems {
            out.push(format!(
                "::error title={}::{}",
                escape(&spec.id, true),
                escape(p, false)
            ));
        }
    }
    for t in &report.unknown_tags {
        out.push(annotation(
            "error",
            &t.file,
            t.tag_line,
            "unknown requirement",
            &format!("spec: {}.{} names no requirement", t.spec, t.requirement),
        ));
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const STYLE: &str = "
:root{color-scheme:light dark;--bg:#fbfbfa;--fg:#1d1d1f;--mute:#6e6e73;--line:#e3e3e0;--card:#fff;
--pass:#1f883d;--fail:#cf222e;--none:#9a6700}
@media(prefers-color-scheme:dark){:root{--bg:#141415;--fg:#ececec;--mute:#9a9a9f;--line:#2c2c2e;--card:#1c1c1e;
--pass:#3fb950;--fail:#f85149;--none:#d29922}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);
font:14px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif}
main{max-width:1100px;margin:0 auto;padding:32px 24px 64px}
h1{font-size:22px;margin:0 0 4px}.sub{color:var(--mute);margin:0 0 24px}
.totals{display:flex;gap:12px;flex-wrap:wrap;margin-bottom:28px}
.tile{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:12px 16px;min-width:120px}
.tile b{display:block;font-size:22px}.tile span{color:var(--mute);font-size:12px}
section{background:var(--card);border:1px solid var(--line);border-radius:10px;margin-bottom:16px;overflow:hidden}
section h2{font-size:15px;margin:0;padding:12px 16px;border-bottom:1px solid var(--line);display:flex;gap:8px;align-items:baseline}
section h2 code{color:var(--mute);font-weight:400;font-size:12px}section h2 .n{margin-left:auto;color:var(--mute);font-weight:400}
table{border-collapse:collapse;width:100%}td,th{padding:8px 12px;border-top:1px solid var(--line);vertical-align:top;text-align:left}
th{font-size:11px;text-transform:uppercase;letter-spacing:.04em;color:var(--mute);font-weight:600;border-top:0}
.id{font-family:ui-monospace,Menlo,monospace;white-space:nowrap}.kind{color:var(--mute);font-size:12px}
.pass{color:var(--pass)}.fail{color:var(--fail)}.no_test{color:var(--none)}
.proof{font-family:ui-monospace,Menlo,monospace;font-size:12px}.proof div{margin:1px 0}
.problem{padding:8px 16px;color:var(--fail);border-top:1px solid var(--line)}
";

/// The traceability page: each spec, each requirement and what kind it is, and the tests and
/// laws that prove it with their results.
pub fn html(report: &Report) -> String {
    let no_test: usize = report
        .specs
        .iter()
        .flat_map(|s| &s.requirements)
        .filter(|r| r.status == Status::NoTest)
        .count();
    let failing: usize = report
        .specs
        .iter()
        .flat_map(|s| &s.requirements)
        .filter(|r| r.status == Status::Fail)
        .count();
    let laws = report.laws();
    let law_tile = if laws.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"tile\"><b>{} / {}</b><span>Bend laws hold</span></div>",
            laws.iter().filter(|l| l.holds).count(),
            laws.len()
        )
    };
    let mut out = String::new();
    let _ = write!(
        out,
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>SpecOS: {} of {} requirements pass</title><style>{STYLE}</style></head><body><main>\
         <h1>{} SpecOS traceability</h1><p class=\"sub\">Each requirement, what kind it is, and the tests and laws that prove it.</p>\
         <div class=\"totals\"><div class=\"tile\"><b>{} / {}</b><span>requirements pass</span></div>\
         <div class=\"tile\"><b class=\"fail\">{failing}</b><span>failing</span></div>\
         <div class=\"tile\"><b class=\"no_test\">{no_test}</b><span>no test</span></div>\
         {law_tile}<div class=\"tile\"><b>{}</b><span>specs</span></div></div>",
        report.passed,
        report.total,
        if report.ok { "✅" } else { "❌" },
        report.passed,
        report.total,
        report.specs.len()
    );
    for spec in &report.specs {
        let _ = write!(
            out,
            "<section><h2>{} <code>{}</code><span class=\"n\">{}/{}</span></h2><table>\
             <tr><th></th><th>Id</th><th>Requirement</th><th>Proved by</th></tr>",
            html_escape(&spec.title),
            html_escape(&spec.path),
            spec.passed,
            spec.total
        );
        for r in &spec.requirements {
            let class = match r.status {
                Status::Pass => "pass",
                Status::Fail => "fail",
                Status::NoTest => "no_test",
            };
            let mut by = String::new();
            for t in &r.tests {
                let c = if t.run.passed {
                    "pass"
                } else if t.run.skipped {
                    "no_test"
                } else {
                    "fail"
                };
                let _ = write!(
                    by,
                    "<div class=\"{c}\">{} {}</div>",
                    html_escape(&proof(t)),
                    test_word(t)
                );
            }
            if !r.unmet.is_empty() {
                let _ = write!(
                    by,
                    "<div class=\"{class}\">not met: {}</div>",
                    html_escape(&r.unmet.join(", "))
                );
            } else if by.is_empty() && r.status == Status::Pass {
                by = "<div class=\"pass\">its acceptance criteria</div>".into();
            }
            if by.is_empty() {
                by = "<div class=\"no_test\">no test</div>".into();
            }
            let why = r.why.as_deref().map_or(String::new(), |w| {
                format!("<div class=\"kind\">Why: {}</div>", html_escape(w))
            });
            let _ = write!(
                out,
                "<tr><td class=\"{class}\">{}</td><td class=\"id\">{}<div class=\"kind\">{}</div></td>\
                 <td>{}{why}<div class=\"kind\">{}:{}</div></td><td class=\"proof\">{by}</td></tr>",
                mark(r.status),
                html_escape(&r.label()),
                kind(&r.id),
                html_escape(&r.text),
                html_escape(&spec.path),
                r.line
            );
        }
        for sc in &spec.success {
            let class = match sc.measure {
                Measure::Measured => "pass",
                Measure::Failing => "fail",
                Measure::NotMeasured => "no_test",
            };
            let mut by = String::new();
            for t in &sc.tests {
                let _ = write!(by, "<div>{} {}</div>", html_escape(&proof(t)), test_word(t));
            }
            let _ = write!(
                out,
                "<tr><td class=\"{class}\">{}</td><td class=\"id\">{}<div class=\"kind\">success criterion</div></td>\
                 <td>{}<div class=\"kind\">{}:{}</div></td><td class=\"proof\">{by}<div class=\"{class}\">{}, does not block</div></td></tr>",
                criterion_mark(sc),
                html_escape(&sc.id),
                html_escape(&sc.text),
                html_escape(&spec.path),
                sc.line,
                sc.measure.word()
            );
        }
        for a in &spec.assumptions {
            let _ = write!(
                out,
                "<tr><td></td><td class=\"id\">{}<div class=\"kind\">assumption</div></td>\
                 <td>{}<div class=\"kind\">{}:{}</div></td><td class=\"proof\">taken as true, not tested</td></tr>",
                html_escape(&a.id),
                html_escape(&a.text),
                html_escape(&spec.path),
                a.line
            );
        }
        out.push_str("</table>");
        for p in &spec.problems {
            let _ = write!(out, "<div class=\"problem\">! {}</div>", html_escape(p));
        }
        out.push_str("</section>");
    }
    for t in &report.unknown_tags {
        let _ = write!(
            out,
            "<div class=\"problem\">! {}:{} spec: {}.{} names no requirement</div>",
            html_escape(&t.file),
            t.tag_line,
            html_escape(&t.spec),
            html_escape(&t.requirement)
        );
    }
    out.push_str("</main></body></html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{check, tests::Fake};
    use crate::spec::parse;
    use crate::tags::scan_text;

    fn report() -> Report {
        let dir = tempfile::tempdir().unwrap();
        let src = "// spec: login.R1\nfn wrong_password() {}\n// spec: login.R2\nfn lockout() {}\n// spec: login.S1\nfn skipped_one() {}\n";
        std::fs::write(dir.path().join("a.rs"), src).unwrap();
        let spec = parse(
            "login",
            "specs/login.md",
            "# Login\n- R1: a, with | pipe\n- R2: b\n- R3: c\n\n```mermaid\nstateDiagram-v2\n  %% S1\n  open --> locked\n```\n",
        );
        let mut runner = Fake::new(vec!["lockout"]);
        runner.skipping = vec!["skipped_one"];
        check(
            dir.path(),
            std::slice::from_ref(&spec),
            std::slice::from_ref(&spec),
            &scan_text("a.rs", src),
            &runner,
        )
    }

    // spec: report.R1
    #[test]
    fn the_summary_leads_with_what_needs_work() {
        let md = summary(&report());
        assert!(
            md.starts_with("### ❌ SpecOS: 1 of 4 requirements pass"),
            "{md}"
        );
        assert!(
            md.contains("| ✗ | `login.R2` | b | lockout (a.rs:4) failed |"),
            "{md}"
        );
        assert!(md.contains("| · | `login.R3` | c | no test |"), "{md}");
        assert!(
            md.contains("| · | `login.S1` | open --> locked | its test was skipped |"),
            "{md}"
        );
        assert!(md.contains("a, with \\| pipe"), "{md}");
        assert!(
            md.contains("<details><summary>login 1/4: specs/login.md</summary>"),
            "{md}"
        );
    }

    // spec: report.R2
    #[test]
    fn annotations_point_at_the_failure_the_spec_line_or_the_skip() {
        let a = annotations(&report());
        assert!(
            a.contains(
                &"::error file=a.rs,line=4,title=login.R2 failed::lockout (a.rs:4): b%0Aboom"
                    .to_string()
            ),
            "{a:?}"
        );
        assert!(
            a.contains(
                &"::error file=specs/login.md,line=4,title=login.R3 has no test::c".to_string()
            ),
            "{a:?}"
        );
        assert!(
            a.iter()
                .any(|l| l
                    .starts_with("::warning file=a.rs,line=6,title=login.S1%3A test skipped::")),
            "{a:?}"
        );
        assert_eq!(a.len(), 3, "{a:?}");
    }

    // spec: report.R5
    #[test]
    fn the_laws_are_shown_first_even_when_all_hold() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("bend/feed")).unwrap();
        std::fs::write(
            root.join("bend/feed/LAWS.bend"),
            "# spec: feed.R1, feed.R2\nlaw limit_zero:\n  x\n",
        )
        .unwrap();
        std::fs::write(
            root.join("bend/feed/PROOF.bend"),
            "import ./LAWS.bend as Laws\n\ndef Laws.limit_zero(xs):\n  {==}\n",
        )
        .unwrap();
        let specs = [parse("feed", "specs/feed.md", "# Feed\n- R1: a\n- R2: b\n")];
        let mut runner = Fake::new(vec![]);
        runner.bend_output = Some("ALL PROOFS CHECK\n".into());
        let report = check(root, &specs, &specs, &crate::tags::scan(root), &runner);
        let md = summary(&report);
        assert!(
            md.contains("#### ✅ Formal proofs (Bend): 1 of 1 laws hold\n\n| | Law | Proves | Where | Result |\n|---|---|---|---|---|\n| ✓ | `limit_zero` | `feed.R1`, `feed.R2` | bend/feed/LAWS.bend:2 | holds |\n"),
            "{md}"
        );
        assert!(md.find("Formal proofs").unwrap() < md.find("| Spec | Pass | Total |").unwrap());
        assert!(html(&report).contains("<b>1 / 1</b><span>Bend laws hold</span>"));
    }

    // spec: report.R3
    #[test]
    fn the_page_traces_each_requirement_to_its_proof() {
        let page = html(&report());
        assert!(page.starts_with("<!DOCTYPE html>"));
        assert!(page.contains("<b>1 / 4</b>"), "{page}");
        assert!(page.contains("S1<div class=\"kind\">state</div>"), "{page}");
        assert!(
            page.contains("<div class=\"fail\">lockout (a.rs:4) failed</div>"),
            "{page}"
        );
        assert!(page.contains("open --&gt; locked"), "{page}");
        assert!(page.contains("specs/login.md:4"), "{page}");
    }

    fn format_report() -> Report {
        let dir = tempfile::tempdir().unwrap();
        let src = "// spec: login.AC-001\nfn locked() {}\n// spec: login.SC-001\nfn bench() {}\n";
        std::fs::write(dir.path().join("a.rs"), src).unwrap();
        let spec = parse(
            "login",
            "specs/login.md",
            "# Login\n- R-001: lock after 5\n  Why: stops guessing.\n  - AC-001: Given 5, then 423\n  - AC-002: Given 4, then 200\n- SC-001: under 200 ms\n- AS-001: one database\n",
        );
        check(
            dir.path(),
            std::slice::from_ref(&spec),
            std::slice::from_ref(&spec),
            &scan_text("a.rs", src),
            &Fake::new(vec![]),
        )
    }

    // spec: format.R-009, format.R-011
    #[test]
    fn the_report_gives_reasons_criteria_success_and_assumptions() {
        let r = format_report();
        let md = summary(&r);
        assert!(
            md.contains("| · | `login.R-001` | lock after 5 | AC-002 has no test |"),
            "{md}"
        );
        assert!(
            md.contains("| · | `login.AC-002 (R-001)` | Given 4, then 200 | no test |"),
            "{md}"
        );
        assert!(
            md.contains(
                "| · | R-001 | lock after 5 (Why: stops guessing.) | not met: AC-002 has no test |"
            ),
            "{md}"
        );
        assert!(
            md.contains("| ✓ | SC-001 | under 200 ms | bench (a.rs:4) passed |"),
            "{md}"
        );
        assert!(
            md.contains("Assumptions (taken as true, not tested):\n\n- AS-001: one database\n"),
            "{md}"
        );

        let page = html(&r);
        assert!(
            page.contains("<div class=\"kind\">Why: stops guessing.</div>"),
            "{page}"
        );
        assert!(
            page.contains("AC-001 (R-001)<div class=\"kind\">acceptance criterion</div>"),
            "{page}"
        );
        assert!(
            page.contains("SC-001<div class=\"kind\">success criterion</div>"),
            "{page}"
        );
        assert!(page.contains("measured, does not block"), "{page}");
        assert!(
            page.contains("AS-001<div class=\"kind\">assumption</div>"),
            "{page}"
        );

        // The requirement standing on its criteria is not annotated itself; AC-002 is.
        let notes = annotations(&r);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].contains("title=login.AC-002 has no test"),
            "{notes:?}"
        );
    }
}
