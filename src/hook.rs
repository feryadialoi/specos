//! `specos hook`: the Claude Code hooks. Reads the hook's JSON on stdin and prints the answer.
//!
//! SessionStart tells the agent which specs exist and records the project's files. Stop runs
//! the specs the agent touched this session and blocks the stop while one of their
//! requirements fails or has no test.

use crate::bend;
use crate::cache::PassCache;
use crate::check::{self, Runner};
use crate::session::{changed_files_specs, touched_specs};
use crate::snapshot;
use crate::spec::{self, Spec};
use crate::tags;
use serde_json::{Value, json};
use std::collections::BTreeSet;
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
            let files = snapshot::take(&root);
            if !file.exists() {
                snapshot::save(&file, &files);
            }
            let law_dirs = bend::law_folders(files.keys().map(String::as_str));
            Some(json!({
            "hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": session_start(&specs, &law_dirs),
            }
            }))
        }
        "Stop" => stop(&input, &root, &specs, runner, state_dir),
        _ => None,
    }
}

fn session_start(specs: &[Spec], law_dirs: &BTreeSet<String>) -> String {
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
    let mut text = format!(
        "This project has SpecOS specs in specs/:\n{}\n\n\
         A spec lists numbered requirements (`- R-001: ...`, or the older `- R1: ...`). An \
         acceptance criterion `- AC-001: Given ..., when ..., then ...` indented under a \
         requirement is an example it must meet: the requirement passes only when each of its \
         acceptance criteria passes. Ids in diagrams are requirements too: `%% ST-001` a state \
         transition, `%% FL-001` a flow, `%% IN-001` an integration in ```mermaid blocks, and \
         `# API-001` an API operation or response in ```openapi blocks (older specs use `S1`, \
         `F1`, `I1`, `A1`). A success criterion `- SC-001: ...` is measured by a tagged test \
         such as a benchmark, and an assumption `- AS-001: ...` is never tested: only these two \
         do not block you. A test proves an id when a comment `spec: <spec>.<id>` (such as \
         `// spec: login.R-002` or `// spec: login.AC-001`) sits on or right above it. \
         Run `specos check <spec>` (or the spec_status tool) to see which requirements pass. \
         When you read or change a spec, or change a file with its tags, you cannot finish \
         until each of its requirements and acceptance criteria has a passing test.",
        list.join("\n")
    );
    if !law_dirs.is_empty() {
        let dirs: Vec<String> = law_dirs
            .iter()
            .map(|d| {
                if d.is_empty() {
                    "./".to_string()
                } else {
                    format!("{d}/")
                }
            })
            .collect();
        text.push_str(&format!(
            "\n\nSome requirements are also proven with Bend, in {}. There, LAWS.bend states \
             laws, each tagged with a requirement (`# spec: feed.R2` above `law ...:`). The \
             laws are the user's: never change LAWS.bend; if a law looks wrong, tell the user. \
             You write the model the laws talk about (model.bend) and a proof of each law in \
             PROOF.bend (`law x` is proven by `def Laws.x`). Run `bend guide` before writing \
             Bend. `specos check` runs `bend PROOF.bend --check-only` and shows each law as \
             holds, broken, unproven or not checked; a law that does not hold counts like a \
             failing test.",
            dirs.join(", ")
        ));
    }
    text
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
    let mut notice = None;
    // The files changed this session, known only when SessionStart took a snapshot.
    let mut changed = None;
    if let Some(before) = snapshot::load(&snapshot_file(input, state_dir)) {
        let now = snapshot::take(root);
        let files = snapshot::changed(&before, &now);
        touched.extend(changed_files_specs(&files, root, specs, &all_tags));
        notice = laws_notice(input, state_dir, &files, &now);
        changed = Some(files);
    }
    let answer = check_touched(
        input,
        root,
        specs,
        runner,
        state_dir,
        &all_tags,
        &touched,
        changed.as_deref(),
    );
    match (answer, notice) {
        (answer, None) => answer,
        (None, Some(n)) => Some(json!({ "systemMessage": n })),
        (Some(mut a), Some(n)) => {
            let text = match a["systemMessage"].as_str() {
                Some(m) => format!("{n}\n{m}"),
                None => n,
            };
            a["systemMessage"] = json!(text);
            Some(a)
        }
    }
}

/// A notice for the user when a LAWS.bend changed during the session: the laws are theirs.
/// Each change is told once.
fn laws_notice(
    input: &Value,
    state_dir: &Path,
    changed: &[String],
    now: &snapshot::Snapshot,
) -> Option<String> {
    let told_file = state_dir.join(format!(
        "{}.laws.json",
        input["session_id"].as_str().unwrap_or("unknown")
    ));
    let mut told = snapshot::load(&told_file).unwrap_or_default();
    let new: Vec<&String> = changed
        .iter()
        .filter(|f| f.rsplit('/').next() == Some(bend::LAWS_FILE))
        // A deleted file is recorded as [0, 0].
        .filter(|f| told.get(*f).copied() != Some(now.get(*f).copied().unwrap_or_default()))
        .collect();
    if new.is_empty() {
        return None;
    }
    for f in &new {
        told.insert((*f).clone(), now.get(*f).copied().unwrap_or_default());
    }
    snapshot::save(&told_file, &told);
    let list: Vec<&str> = new.iter().map(|f| f.as_str()).collect();
    Some(format!(
        "SpecOS: the agent changed {} this session. The laws are yours to write: \
         review the change (git diff {}).",
        list.join(", "),
        list.join(" ")
    ))
}

#[allow(clippy::too_many_arguments)]
fn check_touched(
    input: &Value,
    root: &Path,
    specs: &[Spec],
    runner: &dyn Runner,
    state_dir: &Path,
    all_tags: &[tags::Tag],
    touched: &BTreeSet<String>,
    changed: Option<&[String]>,
) -> Option<Value> {
    if touched.is_empty() {
        return None;
    }
    let chosen: Vec<Spec> = specs
        .iter()
        .filter(|s| touched.contains(&s.id))
        .cloned()
        .collect();
    // Passes are kept only when the snapshot says which files changed: the cache's key
    // stands on that list (see crate::cache).
    let cache = changed.map(|files| {
        let file = state_dir.join(format!(
            "{}.passes.json",
            input["session_id"].as_str().unwrap_or("unknown")
        ));
        PassCache::load(file, root, files)
    });
    let report = check::check_with(root, &chosen, specs, all_tags, runner, cache.as_ref());
    if let Some(cache) = &cache {
        cache.save();
    }

    let counter = state_dir.join(format!(
        "{}.blocks",
        input["session_id"].as_str().unwrap_or("unknown")
    ));
    if report.ok {
        let _ = std::fs::remove_file(&counter);
        return None;
    }
    if let Some(missing) = report.runner_missing() {
        return Some(json!({ "systemMessage": format!("SpecOS: {missing}") }));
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

    // spec: format.R-018
    #[test]
    fn session_start_describes_the_new_ids_and_what_does_not_block() {
        let ctx = session_start(&[], &BTreeSet::new());
        for words in [
            "`- R-001: ...`",
            "`- AC-001: Given ..., when ..., then ...`",
            "passes only when each of its acceptance criteria passes",
            "`%% ST-001`",
            "`%% FL-001`",
            "`%% IN-001`",
            "`# API-001`",
            "`- SC-001: ...`",
            "`- AS-001: ...`",
            "only these two do not block you",
        ] {
            assert!(ctx.contains(words), "{words} missing from: {ctx}");
        }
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

    // spec: hooks.R10
    #[test]
    fn a_passed_test_is_not_run_again_until_a_file_changes() {
        let p = project(BOTH, "cmd/main.go");
        let root = p.dir.path();
        let state = tempfile::tempdir().unwrap();
        let runner = Fake::new(vec![]);
        let runs = |r: &Fake, line: usize| {
            r.calls
                .lock()
                .unwrap()
                .get(&("login_test.go".to_string(), line))
                .copied()
                .unwrap_or(0)
        };

        // Without a session snapshot nothing is remembered: each stop runs the tests.
        let bare = project(BOTH, "login_test.go");
        let bare_state = tempfile::tempdir().unwrap();
        let bare_runner = Fake::new(vec![]);
        for _ in 0..2 {
            assert!(handle(&stop_input(&bare), &bare_runner, bare_state.path()).is_none());
        }
        assert_eq!(runs(&bare_runner, 2), 2);
        assert!(!bare_state.path().join("s1.passes.json").exists());

        let start = json!({"hook_event_name": "SessionStart", "session_id": "s1", "cwd": root});
        handle(&start.to_string(), &runner, state.path()).unwrap();
        std::fs::write(root.join("login.go"), "package login\n").unwrap();
        assert!(handle(&stop_input(&p), &runner, state.path()).is_none());
        assert_eq!((runs(&runner, 2), runs(&runner, 4)), (1, 1));
        // Nothing changed since: no test runs, and the stop is still allowed.
        assert!(handle(&stop_input(&p), &runner, state.path()).is_none());
        assert_eq!((runs(&runner, 2), runs(&runner, 4)), (1, 1));
        // A file changed in the session changes again: both run again.
        std::fs::write(root.join("login.go"), "package login\n// two\n").unwrap();
        assert!(handle(&stop_input(&p), &runner, state.path()).is_none());
        assert_eq!((runs(&runner, 2), runs(&runner, 4)), (2, 2));

        // A failure is never remembered: TestB runs at every stop, the passing TestA once.
        let failing = Fake::new(vec!["TestB"]);
        std::fs::write(root.join("login.go"), "package login\n// three\n").unwrap();
        for _ in 0..2 {
            let out = handle(&stop_input(&p), &failing, state.path()).unwrap();
            assert_eq!(out["decision"], "block");
        }
        assert_eq!((runs(&failing, 2), runs(&failing, 4)), (1, 2));
    }

    // spec: bend.R5
    #[test]
    fn session_start_explains_bend_only_with_laws() {
        let p = project(BOTH, "login_test.go");
        let state = tempfile::tempdir().unwrap();
        let start = |sid: &str| {
            let input =
                json!({"hook_event_name": "SessionStart", "session_id": sid, "cwd": p.dir.path()});
            let out = handle(&input.to_string(), &Fake::new(vec![]), state.path()).unwrap();
            out["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert!(!start("a").contains("Bend"));
        std::fs::create_dir_all(p.dir.path().join("bend/login")).unwrap();
        std::fs::write(p.dir.path().join("bend/login/LAWS.bend"), "law x:\n  y\n").unwrap();
        let ctx = start("b");
        assert!(ctx.contains("proven with Bend, in bend/login/"), "{ctx}");
        assert!(ctx.contains("never change LAWS.bend"), "{ctx}");
    }

    // spec: bend.R4
    #[test]
    fn a_changed_laws_file_is_told_to_the_user_once() {
        let p = project(BOTH, "cmd/main.go");
        let root = p.dir.path();
        std::fs::create_dir_all(root.join("bend/login")).unwrap();
        std::fs::write(root.join("bend/login/LAWS.bend"), "law x:\n  y\n").unwrap();
        let state = tempfile::tempdir().unwrap();
        let runner = Fake::new(vec![]);
        let start = json!({"hook_event_name": "SessionStart", "session_id": "s1", "cwd": root});
        handle(&start.to_string(), &runner, state.path()).unwrap();
        assert!(handle(&stop_input(&p), &runner, state.path()).is_none());

        std::fs::write(root.join("bend/login/LAWS.bend"), "law x:\n  weaker\n").unwrap();
        let out = handle(&stop_input(&p), &runner, state.path()).unwrap();
        let msg = out["systemMessage"].as_str().unwrap();
        assert!(
            msg.contains("the agent changed bend/login/LAWS.bend"),
            "{msg}"
        );
        assert!(out.get("decision").is_none());
        // Told once: the same change says nothing at the next stop.
        assert!(handle(&stop_input(&p), &runner, state.path()).is_none());
    }

    #[test]
    fn no_specs_folder_means_no_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = json!({"hook_event_name": "SessionStart", "cwd": dir.path()}).to_string();
        assert!(handle(&input, &Fake::new(vec![]), dir.path()).is_none());
    }
}
