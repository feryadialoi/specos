# Format

Ids that read on their own (`R-001`, `AC-001`), Given/When/Then acceptance criteria under a requirement, success criteria and assumptions, so a spec carries what spec-kit's does and every testable part of it is checked.

## Requirements

### Ids

- R-001: An id is a kind, a hyphen and three or more digits: `R-001` requirement, `AC-001` acceptance criterion, `ST-001` state transition, `FL-001` flow, `IN-001` integration, `API-001` API operation or response, `SC-001` success criterion, `AS-001` assumption.
- R-002: `R-`, `AC-`, `SC-` and `AS-` ids are list items (`- R-001: text`); `ST-`, `FL-` and `IN-` are Mermaid comments (`%% ST-001`) and `API-` is an OpenAPI comment (`# API-001`), read as `S1`, `F1`, `I1` and `A1` are today.
- R-003: The old ids (`R1`, `S1`, `F1`, `I1`, `A1`) keep working, and a spec may hold both; `R1` and `R-001` are different ids.
- R-004: A tag names the new ids like the old ones, `spec: login.R-001` or `spec: login.AC-001, login.AC-002`.

### Acceptance criteria

- R-005: An `AC-` item indented under a requirement belongs to that requirement; an `AC-` item under no requirement is a problem.
- R-006: An acceptance criterion is checked like a requirement: pass, fail or no test, by its own tagged tests.
- R-007: A requirement with acceptance criteria passes only when each of them passes and each test tagged on the requirement itself passes; one failing or untested criterion makes the requirement fail or have no test, and the output names that criterion.
- R-008: Output shows each acceptance criterion under its requirement, and a criterion's id is printed with its requirement's, such as `AC-001 (R-003)`.
- R-009: An indented `Why:` line under a requirement is its reason: shown by `specos show` and in the report, and not part of the requirement's text.

### Success criteria and assumptions

- R-010: A success criterion may be proven by tagged tests, such as a benchmark, and shows as measured (its tests pass), failing or not measured; it never blocks Stop and never makes `specos check` exit 1, and a failing one is a warning under `--annotate`.
- R-011: An assumption has no status: `specos show` and the report list it, and a tag naming one is a problem, since no test proves an assumption.
- R-012: `specos diff` lists success criteria and assumptions added, changed or removed; a removed or changed one is a warning, never a failure.

### spec-kit

- R-013: A spec-kit requirement line `- **FR-001**: text` is a requirement with id `FR-001`, and `- **SC-001**: text` is a success criterion, so a spec-kit spec is checked without being rewritten.
- R-014: A spec-kit spec at `specs/<folder>/spec.md` has the id `<folder>`, so its tags read `spec: 001-login.FR-001`.

### Tools

- R-015: `specos lint` reports a requirement or criterion holding `[NEEDS CLARIFICATION`, since no test can prove it until a person answers.
- R-016: `specos migrate [<spec>...]` rewrites old ids to new ones with the same number (`R3` to `R-003`, `S1` to `ST-001`, `F1` to `FL-001`, `I1` to `IN-001`, `A1` to `API-001`) in the spec, in every tag naming them and in LAWS.bend tags; `--dry-run` prints the changes and writes nothing.
- R-017: `specos new <name>` writes a spec in the new format, with a drawn block for each part of a design (C4 systems and deployment, ER data, sequence flow, flowchart decision, states, OpenAPI, HTTP message) and sections for requirements and their acceptance criteria, success criteria and assumptions.
- R-018: SessionStart describes the new ids, acceptance criteria, success criteria and assumptions, and that only success criteria and assumptions do not block Stop.
