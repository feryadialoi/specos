# Specs

A spec is a markdown file under `specs/` that lists numbered requirements.

## Requirements

- R1: A list item `- R<n>: text` is a requirement; indented lines below it continue its text, and the first `# ` heading is the spec's title.
- R2: A requirement id used twice in one spec is reported as a problem.
- R3: Specs are found in nested folders under `specs/` (id `auth/login`), and markdown files without requirements are not specs.
- R4: Inside a ```mermaid or ```c4 block, a comment `%% S1`, `%% F1` or `%% I1` on its own line is a requirement (a state transition, a flow, an integration). With text after a colon that text is the requirement; without it, the next diagram line is, and a C4 `Rel(a, b, "label", "tech")` reads `a -> b: label (tech)`.
- R5: Inside a ```openapi block, a YAML comment `# A1` after an operation or a response is a requirement. Without text of its own it reads `METHOD /path` for an operation and `METHOD /path -> status description` for a response.
- R6: Lines inside other code blocks are never requirements, and an id used twice is a problem wherever it was written.
