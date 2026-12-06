//! Laws proven with Bend (bend-lang.com): `bend/<spec>/LAWS.bend` states the laws, the
//! person's own, each tagged with a requirement; `PROOF.bend` beside it proves them, and
//! `model.bend` holds the model they talk about.
//!
//! `bend PROOF.bend --check-only` checks every law in a folder at once and stops at the first
//! error, and for a law with no proof it only says "N TODOs found". SpecOS reads PROOF.bend
//! itself to name the unproven laws, and turns Bend's answer into one state per law.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const LAWS_FILE: &str = "LAWS.bend";
pub const PROOF_FILE: &str = "PROOF.bend";

pub const BEND_MISSING: &str =
    "bend not found: install Bend (bend-lang.com), it checks the laws in LAWS.bend";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LawState {
    /// Bend checked its proof.
    Holds,
    /// Its proof does not check.
    Broken,
    /// PROOF.bend has no proof for it, or the proof has a hole (`?TODO`).
    Unproven,
    /// Bend stopped at an earlier error before reaching it.
    NotChecked,
}

impl LawState {
    pub fn word(self) -> &'static str {
        match self {
            LawState::Holds => "holds",
            LawState::Broken => "broken",
            LawState::Unproven => "unproven",
            LawState::NotChecked => "not checked",
        }
    }
}

/// What became of one law, with the reason when it does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LawResult {
    pub state: LawState,
    pub message: String,
}

/// The `bend` program: on the PATH, or where Bend's installer puts it.
pub fn program() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join("bend"))
            .find(|p| p.is_file())
    });
    on_path.or_else(|| {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(home.join(".bend/bin/bend")).filter(|p| p.is_file())
    })
}

/// Runs `bend PROOF.bend --check-only` in `root/dir` and returns what it printed.
pub fn run(root: &Path, dir: &str) -> Result<String, String> {
    let bend = program().ok_or(BEND_MISSING)?;
    let out = Command::new(bend)
        .args([PROOF_FILE, "--check-only"])
        .current_dir(root.join(dir))
        .output()
        .map_err(|e| format!("bend: {e}"))?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// Each law's result, from PROOF.bend's text (None when the file is missing) and what Bend
/// printed for it.
pub fn results(laws: &[String], proof: Option<&str>, output: &str) -> BTreeMap<String, LawResult> {
    let mut out = BTreeMap::new();
    let Some(proof) = proof else {
        for law in laws {
            out.insert(law.clone(), result(LawState::Unproven, "no PROOF.bend"));
        }
        return out;
    };
    let alias = alias(proof);
    let defs = defs(proof, &alias);
    for law in laws {
        match defs.get(law) {
            None => out.insert(
                law.clone(),
                result(
                    LawState::Unproven,
                    &format!("no `def {alias}.{law}` in PROOF.bend"),
                ),
            ),
            Some(def) if def.has_hole => out.insert(
                law.clone(),
                result(LawState::Unproven, "its proof has a hole (`?`)"),
            ),
            Some(_) => None,
        };
    }

    let rest: Vec<&String> = laws.iter().filter(|l| !out.contains_key(*l)).collect();
    if output.contains("ALL PROOFS CHECK") {
        for law in rest {
            out.insert(law.clone(), result(LawState::Holds, ""));
        }
        return out;
    }
    // "N TODOs found" comes only when nothing else failed; trust it when the count matches
    // the holes SpecOS found itself.
    let unproven = laws.len() - rest.len();
    if todo_count(output) == Some(unproven) && unproven > 0 {
        for law in rest {
            out.insert(law.clone(), result(LawState::Holds, ""));
        }
        return out;
    }
    let error = error_text(output);
    let broken = location(output)
        .and_then(|l| l.strip_prefix(&format!("{alias}.")).map(str::to_string))
        .filter(|l| rest.contains(&l));
    for law in rest {
        let r = match &broken {
            Some(b) if b == law => result(LawState::Broken, &error),
            Some(b) => result(
                LawState::NotChecked,
                &format!("Bend stopped at the broken law {b}"),
            ),
            None => result(LawState::NotChecked, &error),
        };
        out.insert(law.clone(), r);
    }
    out
}

fn result(state: LawState, message: &str) -> LawResult {
    LawResult {
        state,
        message: message.to_string(),
    }
}

/// The name PROOF.bend gives LAWS.bend: `import ./LAWS.bend as Laws` gives `Laws`.
fn alias(proof: &str) -> String {
    proof
        .lines()
        .filter_map(|l| l.trim().strip_prefix("import "))
        .filter(|l| l.contains(LAWS_FILE))
        .find_map(|l| l.split_once(" as ").map(|(_, a)| a.trim().to_string()))
        .unwrap_or_else(|| "LAWS".to_string())
}

struct Def {
    has_hole: bool,
}

/// The proofs in PROOF.bend: `def <alias>.<law>(...)` and whether its body has a hole.
fn defs(proof: &str, alias: &str) -> BTreeMap<String, Def> {
    let prefix = format!("def {alias}.");
    let mut defs = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in proof.lines() {
        let code = line.split('#').next().unwrap_or("");
        if !line.starts_with([' ', '\t']) && !line.trim().is_empty() {
            current = line.strip_prefix(&prefix).map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect()
            });
            if let Some(name) = &current {
                defs.insert(name.clone(), Def { has_hole: false });
            }
        }
        if let Some(name) = &current
            && has_hole(code)
        {
            defs.get_mut(name).expect("inserted above").has_hole = true;
        }
    }
    defs
}

/// A `?name` hole, such as `?TODO`.
fn has_hole(code: &str) -> bool {
    code.match_indices('?').any(|(at, _)| {
        code[at + 1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
    })
}

fn todo_count(output: &str) -> Option<usize> {
    let at = output.find(" TODO")?;
    let before = output[..at].rsplit(|c: char| !c.is_ascii_digit()).next()?;
    before.parse().ok()
}

/// `Laws.c_false` from `Location: Laws.c_false`; None when Bend names no definition.
fn location(output: &str) -> Option<String> {
    output
        .lines()
        .find_map(|l| l.strip_prefix("Location:"))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
}

/// Bend's error lines, such as `- expected : ...` and `- observed : ...`.
fn error_text(output: &str) -> String {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("Error:") {
            inside = true;
            if !rest.trim().is_empty() {
                lines.push(rest.trim().to_string());
            }
            continue;
        }
        if inside {
            if line.starts_with("Context:") || line.starts_with("Location:") {
                break;
            }
            lines.push(line.trim().to_string());
        }
    }
    let text = lines.join("\n").trim().to_string();
    if text.is_empty() {
        output.lines().next().unwrap_or("").trim().to_string()
    } else {
        text
    }
}

/// The folders holding a LAWS.bend among `files` (relative paths).
pub fn law_folders<'a>(files: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    files
        .filter(|f| *f == LAWS_FILE || f.ends_with(&format!("/{LAWS_FILE}")))
        .map(|f| f.rsplit_once('/').map_or("", |(d, _)| d).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROOF: &str = "import Base\nimport ./LAWS.bend as Laws\n\n\
        def Laws.a_ok(xs):\n  {==}\n\n\
        def Laws.c_false(xs):\n  {==}\n\n\
        def Laws.e_hole(xs):\n  ?TODO\n";

    fn laws() -> Vec<String> {
        ["a_ok", "b_open", "c_false", "e_hole"]
            .map(String::from)
            .to_vec()
    }

    fn states(r: &BTreeMap<String, LawResult>) -> Vec<(&str, LawState)> {
        r.iter().map(|(k, v)| (k.as_str(), v.state)).collect()
    }

    // spec: bend.R2
    #[test]
    fn a_broken_law_is_named_and_the_rest_are_not_checked() {
        let output = "SOME PROOFS FAIL\nError:\n- expected : feed.limit(1n, xs)\n- observed : []\n\
            Context:\n- xs : List<&1, Nat>\nLocation: Laws.c_false\n7 | def Laws.c_false(xs):\n";
        let r = results(&laws(), Some(PROOF), output);
        assert_eq!(
            states(&r),
            [
                ("a_ok", LawState::NotChecked),
                ("b_open", LawState::Unproven),
                ("c_false", LawState::Broken),
                ("e_hole", LawState::Unproven),
            ]
        );
        assert_eq!(
            r["c_false"].message,
            "- expected : feed.limit(1n, xs)\n- observed : []"
        );
        assert_eq!(r["a_ok"].message, "Bend stopped at the broken law c_false");

        let r = results(&laws(), Some(PROOF), "ALL PROOFS CHECK\n");
        assert_eq!(r["a_ok"].state, LawState::Holds);
        assert_eq!(r["c_false"].state, LawState::Holds);
    }

    // spec: bend.R3
    #[test]
    fn unproven_laws_are_named_from_proof_bend() {
        let output = "SOME PROOFS FAIL\nError: 2 TODOs found.\nThe code is incomplete.\n";
        let r = results(&laws(), Some(PROOF), output);
        assert_eq!(
            states(&r),
            [
                ("a_ok", LawState::Holds),
                ("b_open", LawState::Unproven),
                ("c_false", LawState::Holds),
                ("e_hole", LawState::Unproven),
            ]
        );
        assert_eq!(r["b_open"].message, "no `def Laws.b_open` in PROOF.bend");

        // A count that does not match what SpecOS found proves nothing about the rest.
        let output = "SOME PROOFS FAIL\nError: 3 TODOs found.\n";
        assert_eq!(
            results(&laws(), Some(PROOF), output)["a_ok"].state,
            LawState::NotChecked
        );

        let r = results(&laws(), None, "");
        assert!(r.values().all(|l| l.state == LawState::Unproven));
    }

    #[test]
    fn an_error_outside_the_laws_leaves_them_not_checked() {
        let output = "SOME PROOFS FAIL\nError:\n- expected : 'def', 'type' or 'law'\n- observed : 'm'\nLocation:\n5 |   zzz\n";
        let r = results(&["a_ok".to_string()], Some(PROOF), output);
        assert_eq!(r["a_ok"].state, LawState::NotChecked);
        assert!(r["a_ok"].message.contains("expected : 'def'"));
    }

    /// Runs the real `bend` on a small project; skipped when Bend is not installed.
    #[test]
    fn real_bend_names_each_law() {
        if program().is_none() {
            eprintln!("bend not installed: skipped");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("bend/feed");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("model.bend"),
            "import Base\n\ndef limit(n: Nat, xs: List<Nat>) -> List<Nat>:\n  match n:\n    \
             case 0n:\n      []\n    case 1n+m:\n      match xs:\n        case []:\n          \
             []\n        case x <> rest:\n          x <> limit(m, rest)\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("LAWS.bend"),
            "import Base\nimport ./model.bend as F\n\nlaw zero:\n  for xs: List<Nat>\n  \
             {F.limit(0n, xs) == [] : List<Nat>}\n\nlaw open:\n  for xs: List<Nat>\n  \
             {F.limit(0n, xs) == [] : List<Nat>}\n",
        )
        .unwrap();
        let proof = "import Base\nimport ./LAWS.bend as Laws\n\ndef Laws.zero(xs):\n  {==}\n";
        std::fs::write(folder.join(PROOF_FILE), proof).unwrap();
        let laws = ["open".to_string(), "zero".to_string()];
        let out = run(dir.path(), "bend/feed").unwrap();
        let r = results(&laws, Some(proof), &out);
        assert_eq!(r["zero"].state, LawState::Holds, "{out}");
        assert_eq!(r["open"].state, LawState::Unproven, "{out}");
    }

    #[test]
    fn finds_law_folders() {
        let files = [
            "bend/feed/LAWS.bend",
            "bend/feed/model.bend",
            "LAWS.bend",
            "x/LAWS.bend.bak",
        ];
        let got: Vec<String> = law_folders(files.into_iter()).into_iter().collect();
        assert_eq!(got, ["", "bend/feed"]);
    }
}
