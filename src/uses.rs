//! Whether a tagged test file uses a changed file in its folder, read from its source.
//!
//! Rust: the test file names the changed file's module (`mod lsp;`, `lsp::`, or `lsp` in a
//! `use`). TypeScript and JavaScript: it imports the changed file by a relative path. Python:
//! an `import` or `from` line names the changed file's module. For every other file, and for
//! files that are a folder's root (`main.rs`, `lib.rs`, `mod.rs`, `build.rs`, `__init__.py`),
//! the answer is yes: the whole folder counts, as in Go, where a folder is one package.

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lang {
    Rust,
    Script,
    Python,
}

fn lang(path: &str) -> Option<Lang> {
    match path.rsplit_once('.')?.1 {
        "rs" => Some(Lang::Rust),
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Some(Lang::Script),
        "py" => Some(Lang::Python),
        _ => None,
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The path without its last extension.
fn stem_path(path: &str) -> &str {
    match path.rsplit_once('.') {
        Some((stem, _)) if !stem.ends_with('/') && !stem.is_empty() => stem,
        _ => path,
    }
}

/// Does the test file `test` use the file `changed`? Both are relative to `root`, and sit in
/// the same folder. When this cannot be told, the answer is yes.
pub fn uses_file(root: &Path, test: &str, changed: &str) -> bool {
    if test == changed {
        return true;
    }
    let Some(kind) = lang(changed) else {
        return true;
    };
    let stem = stem_path(file_name(changed));
    if matches!(stem, "main" | "lib" | "mod" | "build" | "__init__") {
        return true;
    }
    if lang(test) != Some(kind) {
        return true;
    }
    let Ok(text) = std::fs::read_to_string(root.join(test)) else {
        return true;
    };
    match kind {
        Lang::Rust => rust_uses(&text, stem),
        Lang::Script => script_imports(&text, test, changed),
        Lang::Python => python_imports(&text, stem),
    }
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Where the last whole word `word` starts in `text`.
fn last_word(text: &str, word: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut end = text.len();
    while let Some(at) = text[..end].rfind(word) {
        let after = at + word.len();
        if (at == 0 || !is_ident(bytes[at - 1]))
            && (after == bytes.len() || !is_ident(bytes[after]))
        {
            return Some(at);
        }
        end = at;
    }
    None
}

/// The Rust source `text` names the module `module`: `mod module`, a path `module::`, or
/// `module` inside a `use` statement.
fn rust_uses(text: &str, module: &str) -> bool {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(module) {
        let start = from + at;
        let end = start + module.len();
        from = end;
        if (start > 0 && is_ident(bytes[start - 1])) || (end < bytes.len() && is_ident(bytes[end]))
        {
            continue;
        }
        if text[end..].trim_start().starts_with("::") {
            return true;
        }
        let before = text[..start].trim_end();
        if last_word(before, "mod").is_some_and(|at| at + 3 == before.len()) {
            return true;
        }
        if last_word(&text[..start], "use").is_some_and(|at| !text[at..start].contains(';')) {
            return true;
        }
    }
    false
}

/// The script `text` in `test` holds a relative path (`./x`, `../x`) that leads to `changed`,
/// with or without its extension, or to its folder when `changed` is an `index` file.
fn script_imports(text: &str, test: &str, changed: &str) -> bool {
    let index = stem_path(file_name(changed)) == "index";
    for quote in ['\'', '"', '`'] {
        // Every piece is tried, not only every other one: an apostrophe in a comment would
        // shift which pieces sit between quotes.
        for part in text.split(quote).skip(1) {
            if !(part == "." || part.starts_with("./") || part.starts_with("../")) {
                continue;
            }
            let Some(target) = resolve(folder(test), part) else {
                continue;
            };
            if target == changed
                || target == stem_path(changed)
                || stem_path(&target) == stem_path(changed)
                || (index && target == folder(changed))
            {
                return true;
            }
        }
    }
    false
}

/// `spec` read from the folder `dir`, as a path from the project root.
fn resolve(dir: &str, spec: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// The Python source `text` has an `import` or `from` statement naming the module `module`.
fn python_imports(text: &str, module: &str) -> bool {
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim_start();
        if !(line.starts_with("import ") || line.starts_with("from ")) {
            continue;
        }
        let mut statement = line.to_string();
        // `from x import (a,\n b)` goes on until the bracket closes.
        if statement.contains('(') && !statement.contains(')') {
            for more in lines.by_ref() {
                statement.push(' ');
                statement.push_str(more);
                if more.contains(')') {
                    break;
                }
            }
        }
        if statement
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == module)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: hooks.R9
    #[test]
    fn rust_finds_the_module_in_mod_paths_and_use() {
        assert!(rust_uses("mod lsp;\n", "lsp"));
        assert!(rust_uses("let x = crate::lsp::start();", "lsp"));
        assert!(rust_uses("use crate::{graph, lsp};", "lsp"));
        assert!(rust_uses(
            "use crate::{\n    graph,\n    lsp::Client,\n};",
            "lsp"
        ));
        assert!(!rust_uses("let lsp = 1; use crate::graph;", "lsp"));
        assert!(!rust_uses("use crate::lsp_client::X;", "lsp"));
        assert!(!rust_uses("fn mylsp() {}", "lsp"));
    }

    // spec: hooks.R9
    #[test]
    fn scripts_resolve_relative_imports() {
        let t = "src/a.test.ts";
        assert!(script_imports("import { x } from './lsp'", t, "src/lsp.ts"));
        assert!(script_imports(
            "import x from \"./lsp.js\"",
            t,
            "src/lsp.ts"
        ));
        assert!(script_imports(
            "const x = require('../src/lsp')",
            t,
            "src/lsp.ts"
        ));
        assert!(script_imports("import { y } from '.'", t, "src/index.ts"));
        assert!(!script_imports(
            "import { x } from './lspx'",
            t,
            "src/lsp.ts"
        ));
        assert!(!script_imports("import { x } from 'lsp'", t, "src/lsp.ts"));
    }

    // spec: hooks.R9
    #[test]
    fn python_reads_import_and_from_lines() {
        assert!(python_imports("import lsp\n", "lsp"));
        assert!(python_imports("from .lsp import start\n", "lsp"));
        assert!(python_imports(
            "from pkg import (\n  graph,\n  lsp,\n)\n",
            "lsp"
        ));
        assert!(!python_imports("x = lsp\nimport graph\n", "lsp"));
    }
}
