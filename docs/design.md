# Design

How SpecOS is built, and why.

## The problem

A coding agent decides for itself when a task is done. It often stops early: one rule of three
is built, a test is skipped, or a failing test is "left for later". You find out in review or in
production. SpecOS moves the definition of done out of the agent's head and into a file you wrote,
and checks it with tests before the agent may stop.

## Flow

```
  you write                agent works                  SpecOS checks
┌──────────────┐        ┌──────────────────┐        ┌────────────────────┐
│ specs/x.md   │ ─────▶ │ code + tests     │ ─────▶ │ Stop hook          │
│ - R-001: ... │        │ // spec: x.R-001 │        │  touched specs?    │
│ - R-002: ... │        └──────────────────┘        │  run linked tests  │
└──────────────┘                ▲                   │  all ✓ → stop      │
                                │   report          │  else → block      │
                                └───────────────────┴────────────────────┘
```

## Modules

| File | Job |
|---|---|
| `src/spec.rs` | Find the project root, load and parse specs |
| `src/tags.rs` | Scan source files for `spec:` tags and find each tag's test line |
| `src/check.rs` | Run tests through `codeos test`, build and render the report |
| `src/session.rs` | Read a Claude Code transcript and find the touched specs |
| `src/bend.rs` | Run Bend on a folder's PROOF.bend and give each law a state |
| `src/snapshot.rs` | Record the project's files at SessionStart and list what changed at Stop |
| `src/hook.rs` | The SessionStart and Stop hooks, and the block counter |
| `src/mcp.rs` | The stdio MCP server with `spec_read` and `spec_status` |
| `src/main.rs` | The command line |

The test runner sits behind a `Runner` trait, so the unit tests use a fake runner and never start
a real test process.

## Decisions

| Decision | Why |
|---|---|
| Specs are plain markdown in the repo | Reviewed in pull requests like code, readable without SpecOS, no database |
| Requirements are `- R<n>:` list items | Easy to write by hand, easy to parse, stable ids for tags |
| Tests link by comment, not by name | Works in every language with comments, needs no test framework plugin, and survives renaming the test |
| Tests run through CodeOS | CodeOS already knows how to run one test at a line in Rust, Go, Python and JS/TS, and returns JSON. SpecOS does not repeat that work |
| Only touched specs are checked at Stop | An old failing spec must not block unrelated work |
| At most 3 blocks in a row | An agent that cannot meet a requirement, or was told not to, must still be able to stop |
| The agent may not change specs on its own | The spec is the user's contract; the block message says so |
| Single Rust binary, no server | Hooks start fast, and there is nothing to keep running |

## Limits

- Edits made by shell commands (`cat > file`) are not seen by the "changed a file next to a
  tagged test" rule. Running `specos check` through Bash still counts.
- The tag scanner is line-based, not a parser. A `spec:` tag inside a multi-line string can be
  read as a tag.
- Specs say *what* must hold, not *how*. SpecOS checks that a test exists and passes, not that
  the test really proves the requirement. That stays a review question.

## Testing SpecOS

SpecOS checks itself: its own requirements are in `specs/`, and its unit tests are tagged.

```bash
cargo test
specos check     # every SpecOS requirement, through codeos test
```
