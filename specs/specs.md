# Specs

A spec is a markdown file under `specs/` that lists numbered requirements.

## Requirements

- R1: A list item `- R<n>: text` is a requirement; indented lines below it continue its text, and the first `# ` heading is the spec's title.
- R2: A requirement id used twice in one spec is reported as a problem.
- R3: Specs are found in nested folders under `specs/` (id `auth/login`), and markdown files without requirements are not specs.
