//! `specos lint`: requirements a test cannot prove as written. A vague word with no number
//! ("fast", "secure"), a requirement with no text, an API operation marked without the response
//! it must return, and the spec's own problems such as an id used twice.

use crate::spec::{Kind, Spec};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub path: String,
    pub line: usize,
    pub spec: String,
    /// The requirement, or empty for a problem of the whole spec.
    pub requirement: String,
    pub message: String,
}

/// Words that say nothing a test can check until a number says how much.
const VAGUE: &[&str] = &[
    "fast",
    "faster",
    "quick",
    "quickly",
    "slow",
    "soon",
    "timely",
    "responsive",
    "efficient",
    "efficiently",
    "performant",
    "scalable",
    "robust",
    "reliable",
    "reliably",
    "secure",
    "securely",
    "safe",
    "safely",
    "easy",
    "easily",
    "simple",
    "intuitive",
    "user-friendly",
    "seamless",
    "seamlessly",
    "appropriate",
    "appropriately",
    "properly",
    "reasonable",
    "adequate",
    "sufficient",
    "optimal",
    "minimal",
    "etc",
];

const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// `text` without what it quotes in backticks or double quotes: a word named, not used.
fn unquoted(text: &str) -> String {
    let mut out = String::new();
    let mut inside: Option<char> = None;
    for c in text.chars() {
        match inside {
            Some(q) if c == q => inside = None,
            Some(_) => {}
            None if c == '`' || c == '"' => inside = Some(c),
            None => out.push(c),
        }
    }
    out
}

/// The vague words in `text`, when it has no number to pin them down.
fn vague_words(text: &str) -> Vec<String> {
    if text.chars().any(|c| c.is_ascii_digit()) {
        return Vec::new();
    }
    let text = unquoted(text);
    let mut found = Vec::new();
    for word in text.split(|c: char| !(c.is_alphanumeric() || c == '-')) {
        let w = word.trim_matches('-').to_lowercase();
        if VAGUE.contains(&w.as_str()) && !found.contains(&w) {
            found.push(w);
        }
    }
    found
}

/// `METHOD /path` with nothing after it: an operation, not one of its responses.
fn bare_operation(text: &str) -> Option<&str> {
    let (method, path) = text.split_once(' ')?;
    (METHODS.contains(&method) && path.starts_with('/') && !path.contains(' ')).then_some(text)
}

pub fn lint(specs: &[Spec]) -> Vec<Finding> {
    let mut out = Vec::new();
    for spec in specs {
        let finding = |id: &str, line: usize, message: String| Finding {
            path: spec.path.clone(),
            line,
            spec: spec.id.clone(),
            requirement: id.to_string(),
            message,
        };
        for r in spec.requirements.iter().chain(&spec.success) {
            if r.text.trim().is_empty() {
                out.push(finding(&r.id, r.line, format!("{} has no text", r.id)));
                continue;
            }
            // Quoted in backticks or double quotes, it is named, not used.
            if unquoted(&r.text).contains("[NEEDS CLARIFICATION") {
                out.push(finding(
                    &r.id,
                    r.line,
                    format!(
                        "{}: needs clarification; no test can prove it until a person answers",
                        r.id
                    ),
                ));
            }
            for w in vague_words(&r.text) {
                out.push(finding(
                    &r.id,
                    r.line,
                    format!(
                        "{}: \"{w}\" is vague; say it with a number a test can check",
                        r.id
                    ),
                ));
            }
            if r.kind == Kind::Api
                && let Some(op) = bare_operation(&r.text)
            {
                let response = format!("{op} ->");
                let answered = spec
                    .requirements
                    .iter()
                    .any(|o| o.kind == Kind::Api && o.text.starts_with(&response));
                if !answered {
                    out.push(finding(
                        &r.id,
                        r.line,
                        format!(
                            "{}: {op} has no response marked; put `# A<n>` after the response it must return"
                        , r.id),
                    ));
                }
            }
        }
        for p in &spec.problems {
            let line = p
                .split(':')
                .nth(1)
                .and_then(|n| n.parse().ok())
                .unwrap_or(1);
            out.push(finding("", line, p.clone()));
        }
        for (line, message) in &spec.bad_blocks {
            out.push(finding("", *line, message.clone()));
        }
    }
    out
}

pub fn render(findings: &[Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        out.push_str(&format!("{}:{}  {}\n", f.path, f.line, f.message));
    }
    match findings.len() {
        0 => out.push_str("no findings"),
        1 => out.push_str("1 finding"),
        n => out.push_str(&format!("{n} findings")),
    }
    out
}

/// One GitHub warning annotation per finding.
pub fn annotations(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| {
            let title = if f.requirement.is_empty() {
                f.spec.clone()
            } else {
                format!("{}.{}", f.spec, f.requirement)
            };
            format!(
                "::warning file={},line={},title={} lint::{}",
                f.path.replace(',', "%2C").replace(':', "%3A"),
                f.line,
                title.replace(',', "%2C").replace(':', "%3A"),
                f.message.replace('%', "%25").replace('\n', "%0A")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::parse;

    fn messages(text: &str) -> Vec<String> {
        lint(&[parse("search", "specs/search.md", text)])
            .into_iter()
            .map(|f| format!("{}: {}", f.line, f.message))
            .collect()
    }

    // spec: lint.R1
    #[test]
    fn a_vague_word_without_a_number_is_a_finding() {
        assert_eq!(
            messages(
                "# S\n- R1: Search is fast and secure.\n- R2: Search answers within 200 ms, fast.\n- R3: The breakfast menu shows.\n- R4: The word `fast` or \"secure\" is named, not used.\n"
            ),
            [
                "2: R1: \"fast\" is vague; say it with a number a test can check",
                "2: R1: \"secure\" is vague; say it with a number a test can check",
            ]
        );
    }

    // spec: lint.R2
    #[test]
    fn a_requirement_with_no_text_is_a_finding() {
        assert_eq!(messages("# S\n- R1: \n- R2: ok\n"), ["2: R1 has no text"]);
    }

    // spec: lint.R3
    #[test]
    fn an_operation_without_a_marked_response_is_a_finding() {
        let spec = "# S\n\n```openapi\nopenapi: 3.1.0\ninfo: { title: S, version: 1.0.0 }\npaths:\n  /a:\n    get:  # A1\n      responses:\n        '200':\n          description: OK\n  /b:\n    get:  # A2\n      responses:\n        '200':  # A3\n          description: OK\n```\n";
        assert_eq!(
            messages(spec),
            [
                "8: A1: GET /a has no response marked; put `# A<n>` after the response it must return"
            ]
        );
    }

    // spec: format.R-015
    #[test]
    fn needs_clarification_is_a_finding() {
        assert_eq!(
            messages(
                "# S\n- **FR-001**: System MUST unlock after [NEEDS CLARIFICATION: 15 min?]\n- SC-001: [NEEDS CLARIFICATION: target?]\n- R-001: ok\n"
            ),
            [
                "2: FR-001: needs clarification; no test can prove it until a person answers",
                "3: SC-001: needs clarification; no test can prove it until a person answers",
            ]
        );
        // Named in backticks, it is not used.
        assert!(messages("# S\n- R-001: lint reports `[NEEDS CLARIFICATION`\n").is_empty());
        // AC- and AS- ids are not API ids.
        assert!(
            messages("# S\n- R-001: GET /a\n  - AC-001: GET /a\n- AS-001: GET /b\n").is_empty()
        );
    }

    // spec: lint.R4
    #[test]
    fn the_specs_own_problems_are_findings() {
        let findings = lint(&[parse("s", "specs/s.md", "# S\n- R1: a\n- R1: b\n")]);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].line, 3);
        assert_eq!(findings[0].message, "specs/s.md:3: R1 is used twice");
        assert_eq!(
            render(&findings),
            "specs/s.md:3  specs/s.md:3: R1 is used twice\n1 finding"
        );
        assert_eq!(
            annotations(&findings),
            ["::warning file=specs/s.md,line=3,title=s lint::specs/s.md:3: R1 is used twice"]
        );
    }
}
