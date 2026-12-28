//! The blocks of a spec that a viewer draws: Mermaid and C4 diagrams, OpenAPI, HTTP messages.
//! Finds the ones that would not be drawn, or drawn wrong, by the rules MarkdownOS and GitHub
//! draw them with.

use yaml_rust2::{Yaml, YamlLoader};

/// What `specos new` writes, with `{title}` for the spec's title.
pub const TEMPLATE: &str = include_str!("template.md");

/// The Mermaid diagram types MarkdownOS draws.
const TYPES: &[&str] = &[
    "sequenceDiagram",
    "flowchart",
    "graph",
    "stateDiagram-v2",
    "stateDiagram",
    "erDiagram",
    "classDiagram",
    "classDiagram-v2",
    "architecture-beta",
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
];

/// Whether a fence's language is a diagram (`mermaid`, `c4`).
pub fn is_diagram(language: &str) -> bool {
    matches!(language, "mermaid" | "c4" | "c4plantuml")
}

/// Whether a fence's language is an API description.
pub fn is_openapi(language: &str) -> bool {
    matches!(language, "openapi" | "swagger")
}

/// What is wrong with a fenced block, each with the line in the block it is on (from 1; 0 is
/// the opening fence). `info` is all that follows the opening fence.
pub fn problems(info: &str, body: &[&str]) -> Vec<(usize, String)> {
    let language = info.split_whitespace().next().unwrap_or("");
    if is_starter(language, body) {
        return vec![(
            0,
            format!(
                "this {language} block is still the starter of `specos new`; fill it in or delete it"
            ),
        )];
    }
    if is_diagram(language) {
        return diagram(language, body);
    }
    if is_openapi(language) && !info.contains("file=") {
        return openapi(&body.join("\n"));
    }
    let plain = matches!(
        language,
        "" | "text" | "txt" | "plain" | "plaintext" | "ascii" | "diagram"
    );
    if plain && body.iter().any(|l| has_drawn_arrow(l)) {
        return vec![(
            0,
            "a diagram drawn in text; write it as a ```mermaid block (sequenceDiagram, \
             flowchart, stateDiagram-v2, erDiagram or C4Context)"
                .to_string(),
        )];
    }
    Vec::new()
}

/// Whether the block is one of the template's, unchanged but for spacing.
fn is_starter(language: &str, body: &[&str]) -> bool {
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    let body: Vec<String> = body.iter().map(|l| words(l)).collect();
    let mut open: Option<(&str, Vec<String>)> = None;
    for line in TEMPLATE.lines() {
        match (line.strip_prefix("```"), &mut open) {
            (Some(info), None) => open = Some((info, Vec::new())),
            (Some(_), Some((starter, lines))) => {
                if *starter == language && *lines == body {
                    return true;
                }
                open = None;
            }
            (None, Some((_, lines))) => lines.push(words(line)),
            (None, None) => {}
        }
    }
    false
}

fn diagram(language: &str, body: &[&str]) -> Vec<(usize, String)> {
    let mut front_matter = false;
    let first = body.iter().enumerate().find_map(|(i, line)| {
        let line = line.trim();
        if line == "---" {
            front_matter = !front_matter;
            return None;
        }
        (!front_matter && !line.is_empty() && !line.starts_with("%%")).then_some((i + 1, line))
    });
    let Some((at, first)) = first else {
        return vec![(0, "the diagram is empty".to_string())];
    };
    let kind = first.split([' ', '\t', ';']).next().unwrap_or("");
    if language == "mermaid" && !TYPES.contains(&kind) {
        return vec![(
            at,
            format!(
                "`{kind}` is not a diagram type that is drawn; start with one of {}",
                TYPES.join(", ")
            ),
        )];
    }
    if language != "mermaid" || kind.starts_with("C4") {
        return undeclared_relations(body);
    }
    Vec::new()
}

/// C4 relations from or to something the diagram does not declare.
fn undeclared_relations(body: &[&str]) -> Vec<(usize, String)> {
    let calls: Vec<(usize, &str, Vec<&str>)> = body
        .iter()
        .enumerate()
        .filter_map(|(i, line)| {
            let (name, rest) = line.trim().split_once('(')?;
            let is_name = name.chars().all(|c| c.is_alphanumeric() || c == '_');
            let args = rest.split([',', ')']).map(str::trim).collect();
            is_name.then_some((i + 1, name, args))
        })
        .collect();
    let is_relation = |name: &str| name.starts_with("Rel") || name.starts_with("BiRel");
    let declared: Vec<&str> = calls
        .iter()
        .filter(|(_, name, _)| !is_relation(name) && !name.starts_with("Update"))
        .filter_map(|(_, _, args)| args.first().copied())
        .collect();
    let mut out = Vec::new();
    for (line, name, args) in &calls {
        if !is_relation(name) {
            continue;
        }
        // `RelIndex(1, a, b, ...)` has its number first.
        let ends = args.iter().skip(usize::from(*name == "RelIndex")).take(2);
        for end in ends.filter(|end| !declared.contains(end)) {
            out.push((
                *line,
                format!("`{end}` is in a relation but the diagram never declares it"),
            ));
        }
    }
    out
}

fn openapi(text: &str) -> Vec<(usize, String)> {
    // JSON is YAML too.
    let root = match YamlLoader::load_from_str(text) {
        Ok(docs) => docs.into_iter().next().unwrap_or(Yaml::Null),
        Err(e) => {
            return vec![(
                e.marker().line(),
                format!("the OpenAPI block is not valid YAML: {}", e.info()),
            )];
        }
    };
    let has = |key: &str| !root[key].is_badvalue();
    if !(has("openapi") || has("swagger"))
        || !(has("paths") || has("components") || has("webhooks"))
    {
        return vec![(
            0,
            "not an OpenAPI document, so it is not drawn; start with `openapi: 3.1.0`, `info` \
             and `paths`"
                .to_string(),
        )];
    }
    let mut out = Vec::new();
    if root["info"]["title"].is_badvalue() || root["info"]["version"].is_badvalue() {
        out.push((
            0,
            "OpenAPI `info` needs a `title` and a `version`".to_string(),
        ));
    }
    let line_of = |what: &str, nth: usize| {
        let mut lines = text.lines().enumerate().filter(|(_, l)| l.contains(what));
        lines.nth(nth).map_or(0, |(i, _)| i + 1)
    };
    let mut stack = vec![&root];
    // What was reported already: the same mistake again is on a later line.
    let mut told: Vec<&str> = Vec::new();
    while let Some(node) = stack.pop() {
        match node {
            Yaml::Array(items) => stack.extend(items),
            Yaml::Hash(map) => {
                for (key, value) in map {
                    stack.push(value);
                    let Some(key) = key.as_str() else { continue };
                    if key.contains(' ') && value.is_null() {
                        out.push((
                            line_of(key, told.iter().filter(|t| **t == key).count()),
                            format!("`{key}` is cut off from its text by a comma; put the text in quotes"),
                        ));
                        told.push(key);
                    }
                    let Some(target) = value.as_str().filter(|_| key == "$ref") else {
                        continue;
                    };
                    if !resolves(&root, target) && !told.contains(&target) {
                        told.push(target);
                        out.push((
                            line_of(target, 0),
                            format!("`{target}` points to nothing in this block"),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    out.sort();
    out
}

/// Whether a `$ref` inside this document leads somewhere. One to another file is not followed.
fn resolves(root: &Yaml, target: &str) -> bool {
    let Some(path) = target.strip_prefix("#/") else {
        return true;
    };
    let mut node = root;
    for part in path.split('/') {
        let part = part.replace("~1", "/").replace("~0", "~");
        node = &node[part.as_str()];
    }
    !node.is_badvalue()
}

/// Whether a line draws an arrow between things: `a ──► b`, `a --> b`, `a -> b -> c`, or a line
/// of only `│` and `▼`. A file tree (`├── src`), a table and rustc's ` --> file` do not.
fn has_drawn_arrow(line: &str) -> bool {
    let is_line = |c: char| "─━═".contains(c);
    let chars: Vec<char> = line.chars().collect();
    let joined = chars.windows(2).any(|w| {
        (is_line(w[0]) && ">►▶▸→".contains(w[1])) || ("<◄◀◂←".contains(w[0]) && is_line(w[1]))
    });
    let down = line.contains(['▼', '▲']) && line.chars().all(|c| " \t│┃║|▼▲".contains(c));
    let between = |arrow: &str| {
        line.split_once(arrow)
            .is_some_and(|(a, b)| !a.trim().is_empty() && !b.trim().is_empty())
    };
    let ascii = !line.contains("<!--") && (between("-->") || between("==>"));
    let chain = [" -> ", " → "]
        .iter()
        .any(|arrow| line.matches(arrow).count() >= 2);
    joined || down || ascii || chain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(info: &str, text: &str) -> Vec<(usize, String)> {
        problems(info, &text.lines().collect::<Vec<_>>())
    }

    // spec: lint.R5
    #[test]
    fn arrows_drawn_in_a_plain_block_are_found() {
        for line in [
            "tool call ─> 1. rules ── clearly safe ──> run",
            "client ──► api-gateway",
            "gateway ◄── auth",
            "      │        ▼",
            "client --> server",
            "client -> gateway -> auth",
            "client → gateway → auth",
        ] {
            assert_eq!(of("", line).len(), 1, "{line}");
            assert_eq!(of("text", line).len(), 1, "{line}");
        }
    }

    // spec: lint.R5
    #[test]
    fn trees_tables_output_and_code_are_not_diagrams() {
        for line in [
            "├── src",
            "│   └── main.rs",
            "┌──────┬──────┐",
            "  --> src/main.rs:3:5",
            "<!-- a comment --> text",
            "fn parse(text: &str) -> Spec",
            "[ Choose a plan ▼ ]",
        ] {
            assert_eq!(of("", line), [], "{line}");
        }
        assert_eq!(of("haskell", "f :: a -> b -> c"), []);
    }

    // spec: lint.R7
    #[test]
    fn a_diagram_that_is_not_drawn_is_found() {
        assert_eq!(of("mermaid", "flowchart LR\n  a --> b"), []);
        assert_eq!(
            of(
                "mermaid",
                "---\ntitle: T\n---\n%% note\ngraph TD;\n  a --> b"
            ),
            []
        );
        assert_eq!(of("mermaid", "")[0].1, "the diagram is empty");
        let wrong = of("mermaid", "\nsequence\n  A->>B: hi");
        assert_eq!(wrong[0].0, 2);
        assert!(wrong[0].1.starts_with("`sequence` is not a diagram type"));
    }

    // spec: lint.R7
    #[test]
    fn a_c4_relation_to_nothing_is_found() {
        let c4 = "C4Context\n  Person(user, \"User\")\n  System_Boundary(b, \"Shop\") {\n    System(app, \"App\")\n  }\n  Rel(user, app, \"uses\")\n  Rel(app, mail, \"sends\")";
        for (info, c4) in [("mermaid", c4), ("c4", c4)] {
            assert_eq!(
                of(info, c4),
                [(
                    7,
                    "`mail` is in a relation but the diagram never declares it".to_string()
                )]
            );
        }
    }

    // spec: lint.R8
    #[test]
    fn an_openapi_block_that_is_not_drawn_right_is_found() {
        let head = "openapi: 3.1.0\ninfo: { title: T, version: 1.0.0 }\n";
        let ok = format!(
            "{head}paths:\n  /a:\n    get:\n      responses:\n        '200': {{ $ref: '#/components/responses/Ok' }}\ncomponents:\n  responses:\n    Ok: {{ description: Fine }}"
        );
        assert_eq!(of("openapi", &ok), []);
        assert_eq!(of("openapi file=api.yaml", ""), []);
        assert!(
            of("openapi", "paths:\n  /a: {}")[0]
                .1
                .starts_with("not an OpenAPI document")
        );
        assert_eq!(
            of("openapi", "openapi: 3.1.0\npaths: {}")[0].1,
            "OpenAPI `info` needs a `title` and a `version`"
        );
        let broken = of(
            "openapi",
            &format!("{head}paths:\n  /a:\n    get:\n      summary: Fails: always"),
        );
        assert_eq!(broken[0].0, 6, "{broken:?}");
        assert!(broken[0].1.contains("not valid YAML"));
        let lost = of(
            "openapi",
            &format!(
                "{head}paths:\n  /a:\n    get:\n      responses:\n        '201': {{ description: Created, status pending }}\n        '200': {{ $ref: '#/components/responses/Ok' }}"
            ),
        );
        assert_eq!(
            lost,
            [
                (
                    7,
                    "`status pending` is cut off from its text by a comma; put the text in quotes"
                        .to_string()
                ),
                (
                    8,
                    "`#/components/responses/Ok` points to nothing in this block".to_string()
                ),
            ]
        );
    }

    // spec: lint.R6
    #[test]
    fn a_starter_is_found_until_it_is_filled_in() {
        let starter = "flowchart TD\nstart[\"What comes in\"] --> check{\"Question?\"}\ncheck -->|yes| one[\"What happens\"]\ncheck -->|no| two[\"What happens instead\"]";
        assert!(of("mermaid", starter)[0].1.contains("still the starter"));
        assert_eq!(of("mermaid", &starter.replace("Question", "Locked")), []);
    }
}
