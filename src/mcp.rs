//! `specos mcp`: a stdio MCP server with two tools, spec_read and spec_status.

use crate::check::{self, Runner};
use crate::spec::{self, Spec, normalize_id};
use crate::tags::{self, Tag};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub fn serve(runner: &dyn Runner) -> Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&line, runner) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// What an agent is told when it connects, so a spec written by hand gets proper diagrams too.
const INSTRUCTIONS: &str = "Start every spec with `specos new <name>`: the file it writes shows \
the format of each part (C4 systems and deployment, ER data, sequence flows, flowchart decisions, \
states, OpenAPI, HTTP messages, requirements). Fill in the parts that fit and delete the rest. \
Diagrams are ```mermaid blocks and the API is an ```openapi block, never arrows drawn in text. \
Before you hand a spec over, run `specos lint <spec>`, then look at each block drawn (`codeos \
preview <file>`, or MarkdownOS) and check it against the requirements.";

/// The reply to one JSON-RPC message, or nothing for a notification.
pub fn handle(line: &str, runner: &dyn Runner) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(json!({"jsonrpc": "2.0", "id": null,
            "error": {"code": -32700, "message": "parse error"}}));
    };
    let id = msg.get("id").cloned()?;
    let result = match msg["method"].as_str().unwrap_or("") {
        "initialize" => json!({
            "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "specos", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS,
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = msg["params"]["name"].as_str().unwrap_or("");
            let args = &msg["params"]["arguments"];
            match call(name, args, runner) {
                Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                Err(e) => {
                    json!({"content": [{"type": "text", "text": format!("{e:#}")}], "isError": true})
                }
            }
        }
        other => {
            return Some(json!({"jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": format!("unknown method {other}")}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tools() -> Value {
    let root = json!({"type": "string",
        "description": "Project folder (or any folder inside it). Defaults to the session's project."});
    json!([
        {
            "name": "spec_read",
            "description": "Read a SpecOS spec: its requirements and the tests linked to each (by `spec: <spec>.<id>` comments). Without spec, list the project's specs. Does not run tests.",
            "inputSchema": {"type": "object", "properties": {
                "spec": {"type": "string", "description": "Spec id such as login, or its path specs/login.md"},
                "root": root,
            }},
        },
        {
            "name": "spec_status",
            "description": "Run the tests and Bend laws linked to a spec's requirements and report each requirement as pass, fail or no test. Without spec, every spec.",
            "inputSchema": {"type": "object", "properties": {
                "spec": {"type": "string", "description": "Spec id such as login, or its path specs/login.md"},
                "root": root,
            }},
        },
    ])
}

fn call(name: &str, args: &Value, runner: &dyn Runner) -> Result<String> {
    let start = match args["root"].as_str() {
        Some(r) => PathBuf::from(r),
        None => std::env::var_os("CLAUDE_PROJECT_DIR")
            .map(PathBuf::from)
            .unwrap_or(std::env::current_dir()?),
    };
    let root = spec::find_root(&start)
        .with_context(|| format!("no specs/ folder at or above {}", start.display()))?;
    let specs = spec::load_all(&root)?;
    let wanted = args["spec"].as_str().map(normalize_id);
    match name {
        "spec_read" => {
            let all_tags = tags::scan(&root);
            match wanted {
                None => Ok(list(&specs)),
                Some(id) => Ok(describe(&root, find(&specs, &id)?, &all_tags)),
            }
        }
        "spec_status" => {
            let chosen = match &wanted {
                None => specs.clone(),
                Some(id) => vec![find(&specs, id)?.clone()],
            };
            let all_tags = tags::scan(&root);
            let report = check::check(&root, &chosen, &specs, &all_tags, runner);
            Ok(check::render(&report))
        }
        _ => bail!("unknown tool {name}"),
    }
}

pub fn find<'a>(specs: &'a [Spec], id: &str) -> Result<&'a Spec> {
    specs.iter().find(|s| s.id == id).with_context(|| {
        let names: Vec<&str> = specs.iter().map(|s| s.id.as_str()).collect();
        format!("no spec {id}; the specs are: {}", names.join(", "))
    })
}

pub fn list(specs: &[Spec]) -> String {
    if specs.is_empty() {
        return "No specs yet. Create one with `specos new <name>`.".into();
    }
    let mut out = String::new();
    for s in specs {
        let _ = writeln!(
            out,
            "{}  {}  {} requirements  ({})",
            s.id,
            s.title,
            s.requirements.len(),
            s.path
        );
    }
    out.trim_end().to_string()
}

/// The spec's file, then each requirement with the tests linked to it.
pub fn describe(root: &Path, spec: &Spec, tags: &[Tag]) -> String {
    let text = std::fs::read_to_string(root.join(&spec.path)).unwrap_or_default();
    let mut out = format!("{}\n\n{}\n\nLinked tests:\n", spec.path, text.trim_end());
    let linked = |id: &str| -> String {
        let linked: Vec<String> = tags
            .iter()
            .filter(|t| t.spec == spec.id && t.requirement == id)
            .map(|t| {
                let kind = if t.file.rsplit('/').next() == Some(crate::bend::LAWS_FILE) {
                    "law "
                } else {
                    ""
                };
                match &t.test_name {
                    Some(n) => format!("{kind}{n} {}:{}", t.file, t.test_line),
                    None => format!("{kind}{}:{}", t.file, t.test_line),
                }
            })
            .collect();
        if linked.is_empty() {
            "no test".to_string()
        } else {
            linked.join(", ")
        }
    };
    for req in &spec.requirements {
        match &req.parent {
            // An acceptance criterion under its requirement.
            Some(p) => {
                let _ = writeln!(out, "    {} ({p})  {}", req.id, linked(&req.id));
            }
            None => {
                let _ = writeln!(out, "  {}  {}", req.id, linked(&req.id));
            }
        }
        if let Some(why) = &req.why {
            let _ = writeln!(out, "      Why: {why}");
        }
    }
    if !spec.success.is_empty() {
        out.push_str("Success criteria (measured, never blocking):\n");
        for sc in &spec.success {
            let _ = writeln!(out, "  {}  {}", sc.id, linked(&sc.id));
        }
    }
    if !spec.assumptions.is_empty() {
        out.push_str("Assumptions (taken as true, not tested):\n");
        for a in &spec.assumptions {
            let _ = writeln!(out, "  {}  {}", a.id, a.text);
        }
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::tests::Fake;

    fn rpc(method: &str, params: Value) -> String {
        json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string()
    }

    // spec: mcp.R3
    #[test]
    fn initialize_tells_the_agent_how_to_write_a_spec() {
        let r = handle(&rpc("initialize", json!({})), &Fake::new(vec![])).unwrap();
        let told = r["result"]["instructions"].as_str().unwrap();
        for part in ["specos new", "```mermaid", "```openapi", "specos lint"] {
            assert!(told.contains(part), "{part}");
        }
    }

    #[test]
    fn answers_initialize_and_lists_two_tools() {
        let r = handle(
            &rpc("initialize", json!({"protocolVersion": "2025-03-26"})),
            &Fake::new(vec![]),
        )
        .unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        let r = handle(&rpc("tools/list", json!({})), &Fake::new(vec![])).unwrap();
        let names: Vec<_> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].clone())
            .collect();
        assert_eq!(names, ["spec_read", "spec_status"]);
        assert!(
            handle(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                &Fake::new(vec![])
            )
            .is_none()
        );
    }

    // spec: mcp.R1
    #[test]
    fn spec_read_shows_requirements_with_their_tests() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("specs")).unwrap();
        std::fs::write(
            dir.path().join("specs/login.md"),
            "# Login\n- R1: a\n- R2: b\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("a_test.go"),
            "// spec: login.R1\nfunc TestA() {}\n",
        )
        .unwrap();
        let args = json!({"name": "spec_read", "arguments": {"spec": "login", "root": dir.path()}});
        let r = handle(&rpc("tools/call", args), &Fake::new(vec![])).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("R1  TestA a_test.go:2"), "{text}");
        assert!(text.contains("R2  no test"), "{text}");

        let args = json!({"name": "spec_read", "arguments": {"root": dir.path()}});
        let r = handle(&rpc("tools/call", args), &Fake::new(vec![])).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(text, "login  Login  2 requirements  (specs/login.md)");
    }

    // spec: format.R-009, format.R-011
    #[test]
    fn show_gives_each_reason_criterion_and_assumption() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("specs")).unwrap();
        std::fs::write(
            dir.path().join("specs/login.md"),
            "# Login\n- R-001: lock after 5\n  Why: stops guessing.\n  - AC-001: Given 5, then 423\n- SC-001: under 200 ms\n- AS-001: one database\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("a_test.go"),
            "// spec: login.AC-001\nfunc TestLock() {}\n",
        )
        .unwrap();
        let args = json!({"name": "spec_read", "arguments": {"spec": "login", "root": dir.path()}});
        let r = handle(&rpc("tools/call", args), &Fake::new(vec![])).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.ends_with(
                "Linked tests:\n  R-001  no test\n      Why: stops guessing.\n    AC-001 (R-001)  TestLock a_test.go:2\n\
                 Success criteria (measured, never blocking):\n  SC-001  no test\n\
                 Assumptions (taken as true, not tested):\n  AS-001  one database"
            ),
            "{text}"
        );
    }

    // spec: mcp.R2
    #[test]
    fn spec_status_runs_the_tests() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("specs")).unwrap();
        std::fs::write(dir.path().join("specs/login.md"), "# Login\n- R1: a\n").unwrap();
        std::fs::write(
            dir.path().join("a_test.go"),
            "// spec: login.R1\nfunc TestA() {}\n",
        )
        .unwrap();
        let args = json!({"name": "spec_status", "arguments": {"spec": "specs/login.md", "root": dir.path()}});
        let r = handle(&rpc("tools/call", args), &Fake::new(vec!["TestA"])).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("✗ R1  TestA  a_test.go:2  FAIL"), "{text}");

        let args =
            json!({"name": "spec_status", "arguments": {"spec": "nope", "root": dir.path()}});
        let r = handle(&rpc("tools/call", args), &Fake::new(vec![])).unwrap();
        assert_eq!(r["result"]["isError"], true);
    }
}
