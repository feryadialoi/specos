//! `specos hook`: the Claude Code hooks. Reads the hook's JSON on stdin and prints the answer.
//!
//! SessionStart tells the agent which specs exist and records the project's files. Stop runs
//! the specs the agent touched this session and blocks the stop while one of their
//! requirements fails or has no test.

use crate::check::{self, Runner};
use crate::session::{changed_files_specs, touched_specs};
use crate::snapshot;
use crate::spec::{self, Spec};
use crate::tags;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// After this many blocks in a row the agent may stop anyway, so a requirement it cannot
/// meet does not keep it looping forever.
pub const MAX_BLOCKS: u32 = 3;

/// The JSON to print for the hook `input`, or nothing.
pub fn handle(input: &str, runner: &dyn Runner, state_dir: &Path) -> Option<Value> {
    let input: Value = serde_json::from_str(input).ok()?;
    let cwd = input["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())?;
    let root = spec::find_root(&cwd)?;
    let specs = spec::load_all(&root).ok()?;
    if specs.is_empty() {
        return None;
    }
    match input["hook_event_name"].as_str()? {
        "SessionStart" => {
            // A resumed or compacted session keeps its first snapshot, so changes made
            // before the compaction still count.
            let file = snapshot_file(&input, state_dir);
            if !file.exists() {
                snapshot::save(&file, &snapshot::take(&root));
            }
            Some(json!({
            "hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": session_start(&specs),
            }
            }))
        }
        "Stop" => stop(&input, &root, &specs, runner, state_dir),
        _ => None,
    }
}

fn session_start(specs: &[Spec]) -> String {
    let list: Vec<String> = specs
        .iter()
        .map(|s| {
            format!(
                "- {} ({}): {} requirements",
                s.id,
                s.title,
                s.requirements.len()
            )
        })
        .collect();
    format!(
        "This project has SpecOS specs in specs/:\n{}\n\n\
         A spec lists numbered requirements (`- R1: ...`). A test proves a requirement when a \
         comment `spec: <spec>.<id>` (such as `// spec: login.R2`) sits on or right above it. \
         Run `specos check <spec>` (or the spec_status tool) to see which requirements pass. \
         When you read or change a spec, or change a file with its tags, you cannot finish \
         until each of its requirements has a passing test.",
        list.join("\n")
    )
}

fn stop(
    input: &Value,
    root: &Path,
    specs: &[Spec],
    runner: &dyn Runner,
    state_dir: &Path,
) -> Option<Value> {
    let transcript = std::fs::read_to_string(input["transcript_path"].as_str()?).ok()?;
    let all_tags = tags::scan(root);
    let mut touched = touched_specs(&transcript, root, specs, &all_tags);
    if let Some(before) = snapshot::load(&snapshot_file(input, state_dir)) {
        let files = snapshot::changed(&before, &snapshot::take(root));
        touched.extend(changed_files_specs(&files, specs, &all_tags));
    }
    if touched.is_empty() {
        return None;
    }
    let chosen: Vec<Spec> = specs
        .iter()
        .filter(|s| touched.contains(&s.id))
        .cloned()
        .collect();
    let report = check::check(root, &chosen, specs, &all_tags, runner);

    let counter = state_dir.join(format!(
        "{}.blocks",
        input["session_id"].as_str().unwrap_or("unknown")
    ));
    if report.ok {
        let _ = std::fs::remove_file(&counter);
        return None;
    }
    if report.runner_missing() {
        return Some(json!({ "systemMessage": format!("SpecOS: {}", check::CODEOS_MISSING) }));
    }
    let blocks: u32 = std::fs::read_to_string(&counter)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    let text = check::render(&report);
    if blocks >= MAX_BLOCKS {
        let _ = std::fs::remove_file(&counter);
        return Some(json!({
            "systemMessage": format!(
                "SpecOS: specs still not met after {MAX_BLOCKS} tries, the agent stopped anyway.\n{text}"
            )
        }));
    }
    let _ = std::fs::create_dir_all(state_dir);
    let _ = std::fs::write(&counter, (blocks + 1).to_string());
    Some(json!({
        "decision": "block",
        "reason": format!(
            "SpecOS: the specs you worked on are not met yet.\n\n{text}\n\n\
             Make each requirement pass: fix the failing tests, and add a test with a \
             `spec: <spec>.<id>` comment for each requirement marked \"no test\". If a \
             requirement is wrong, tell the user instead of changing the spec on your own."
        ),
    }))
}

fn snapshot_file(input: &Value, state_dir: &Path) -> PathBuf {
    state_dir.join(format!(
        "{}.snapshot.json",
        input["session_id"].as_str().unwrap_or("unknown")
    ))
}

pub fn state_dir() -> PathBuf {
    std::env::temp_dir().join("specos")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::tests::Fake;

    struct Project {
        dir: tempfile::TempDir,
        transcript: PathBuf,
    }

    fn project(test_src: &str, edits: &str) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        std::fs::write(root.join("specs/login.md"), "# Login\n- R1: a\n- R2: b\n").unwrap();
        std::fs::write(
            root.join("specs/other.md"),
            "# Other\n- R1: never touched\n",
        )
        .unwrap();
        std::fs::write(root.join("login_test.go"), test_src).unwrap();
        let line = json!({
            "type": "assistant",
            "message": {"content": [{"type": "tool_use", "name": "Edit",
                "input": {"file_path": root.join(edits)}}]}
        });
        let transcript = root.join("t.jsonl");
        std::fs::write(&transcript, line.to_string()).unwrap();
        Project { dir, transcript }
    }

    fn stop_input(p: &Project) -> String {
        json!({
            "hook_event_name": "Stop",
            "session_id": "s1",
            "cwd": p.dir.path(),
            "transcript_path": p.transcript,
        })
        .to_string()
    }

    const BOTH: &str = "// spec: login.R1\nfunc TestA() {}\n// spec: login.R2\nfunc TestB() {}\n";

    // spec: hooks.R1
    #[test]
    fn session_start_lists_the_specs() {
        let p = project(BOTH, "login_test.go");
        let input = json!({"hook_event_name": "SessionStart", "cwd": p.dir.path()}).to_string();
        let out = handle(&input, &Fake::new(vec![]), p.dir.path()).unwrap();
        let ctx = out["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(ctx.contains("- login (Login): 2 requirements"), "{ctx}");
        assert!(ctx.contains("- other (Other): 1 requirements"), "{ctx}");
    }

    // spec: hooks.R2
    #[test]
    fn stop_blocks_while_a_touched_spec_fails_or_lacks_a_test() {
        let p = project("// spec: login.R1\nfunc TestA() {}\n", "login_test.go");
        let state = p.dir.path().join("state");
        let out = handle(&stop_input(&p), &Fake::new(vec![]), &state).unwrap();
        assert_eq!(out["decision"], "block");
        let reason = out["reason"].as_str().unwrap();
        assert!(reason.contains("· R2  no test"), "{reason}");
        // `other` was never touched, so it is not checked.
        assert!(!reason.contains("specs/other.md"), "{reason}");

        let p = project(BOTH, "login_test.go");
        let out = handle(&stop_input(&p), &Fake::new(vec!["TestB"]), &state).unwrap();
        assert_eq!(out["decision"], "block");
    }

    // spec: hooks.R4
    #[test]
    fn stop_allows_when_touched_specs_pass_or_nothing_was_touched() {
        let p = project(BOTH, "login_test.go");
        let state = p.dir.path().join("state");
        assert!(handle(&stop_input(&p), &Fake::new(vec![]), &state).is_none());

        // A file in another folder than the tagged test touches nothing.
        let p = project(BOTH, "cmd/main.go");
        assert!(handle(&stop_input(&p), &Fake::new(vec!["TestB"]), &state).is_none());
    }

    // spec: hooks.R5
    #[test]
    fn stop_gives_up_after_three_blocks() {
        let p = project("// spec: login.R1\nfunc TestA() {}\n", "login_test.go");
        let state = p.dir.path().join("state");
        let runner = Fake::new(vec![]);
        for _ in 0..MAX_BLOCKS {
            let out = handle(&stop_input(&p), &runner, &state).unwrap();
            assert_eq!(out["decision"], "block");
        }
        let out = handle(&stop_input(&p), &runner, &state).unwrap();
        assert!(out.get("decision").is_none());
        assert!(
            out["systemMessage"]
                .as_str()
                .unwrap()
                .contains("after 3 tries")
        );
        // The count starts again.
        let out = handle(&stop_input(&p), &runner, &state).unwrap();
        assert_eq!(out["decision"], "block");
    }

    // spec: hooks.R8
    #[test]
    fn files_changed_on_disk_during_the_session_touch_their_specs() {
        // The transcript shows only an edit in another folder, as when the agent writes
        // files through Bash.
        let p = project("// spec: login.R1\nfunc TestA() {}\n", "cmd/main.go");
        let root = p.dir.path();
        let state = tempfile::tempdir().unwrap();
        let runner = Fake::new(vec![]);
        let start = json!({"hook_event_name": "SessionStart", "session_id": "s1", "cwd": root});
        handle(&start.to_string(), &runner, state.path()).unwrap();

        // Files that existed before the session do not count.
        assert!(handle(&stop_input(&p), &runner, state.path()).is_none());

        std::fs::write(root.join("login.go"), "package login\n").unwrap();
        let out = handle(&stop_input(&p), &runner, state.path()).unwrap();
        assert_eq!(out["decision"], "block");
        let reason = out["reason"].as_str().unwrap();
        assert!(reason.contains("· R2  no test"), "{reason}");
        assert!(!reason.contains("specs/other.md"), "{reason}");

        // A spec file changed on disk touches that spec.
        std::fs::write(root.join("specs/other.md"), "# Other\n- R1: changed\n").unwrap();
        let out = handle(&stop_input(&p), &runner, state.path()).unwrap();
        assert!(out["reason"].as_str().unwrap().contains("specs/other.md"));

        // A second SessionStart (resume, compaction) keeps the first snapshot.
        handle(&start.to_string(), &runner, state.path()).unwrap();
        let out = handle(&stop_input(&p), &runner, state.path()).unwrap();
        assert!(out["reason"].as_str().unwrap().contains("specs/other.md"));
    }

    #[test]
    fn no_specs_folder_means_no_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = json!({"hook_event_name": "SessionStart", "cwd": dir.path()}).to_string();
        assert!(handle(&input, &Fake::new(vec![]), dir.path()).is_none());
    }
}
