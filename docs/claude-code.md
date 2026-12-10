# Claude Code

The SpecOS plugin connects specs to a Claude Code session in three ways: it tells the agent the
specs exist, it gives the agent tools to read and check them, and it stops the agent from
finishing while a spec it worked on is not met.

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | sh
```

This downloads the prebuilt `specos` binary into `~/.local/bin`, adds the `specos` plugin
marketplace and installs the plugin `specos@specos`. `specos update` installs newer releases. Restart Claude Code (or run `/reload-plugins`) afterwards.

SpecOS runs tests through [CodeOS](https://github.com/feryadialoi/codeos); install it too.

To try the plugin for one session without installing it:

```bash
cargo build --release
PATH="$PWD/target/release:$PATH" claude --plugin-dir "$PWD"
```

## What the plugin adds

| Part | When | What it does |
|---|---|---|
| SessionStart hook | A session starts in a project with `specs/` | Lists the specs and explains tags and `specos check`, so the agent knows the contract. Records the project's files, so Stop can see what changed |
| Stop hook | The agent tries to end its turn | Checks the specs the agent touched, and blocks the stop while one is not met |
| `spec_read` tool | The agent calls it | Returns a spec and the tests linked to each requirement, or the list of specs |
| `spec_status` tool | The agent calls it | Runs a spec's tests and returns the report |

In a project without a `specs/` folder the hooks print nothing and cost nothing.

## The Stop hook, step by step

1. Claude Code runs `specos hook` with the session's transcript path.
2. SpecOS reads the transcript, compares the project's files with the record taken at
   SessionStart, and finds the [touched specs](concepts.md#touched-specs).
   Nothing touched means the agent may stop.
3. It runs the touched specs' tests (the same as `specos check <spec>`).
4. Every requirement and acceptance criterion passes: the agent may stop. Success criteria and
   assumptions are shown but never block.
5. Otherwise it blocks the stop and hands the report to the agent as the reason:

```
SpecOS: the specs you worked on are not met yet.

specs/login.md  Login  2/3
  ✓ R-001  TestWrongPassword  login_test.go:6
  ✓ R-002  TestRightPassword  login_test.go:13
  · R-003  no test  (5 wrong passwords in a row lock the user: every attempt after that returns 423, even with the right password.)
2 of 3 requirements pass

Make each requirement pass: fix the failing tests, and add a test with a `spec: <spec>.<id>`
comment for each requirement marked "no test". If a requirement is wrong, tell the user
instead of changing the spec on your own.
```

The agent reads that, keeps working, and tries to stop again. The hook runs again.

### Limits that keep it safe

| Case | Behavior |
|---|---|
| 3 blocks in a row in one session | The 4th stop is allowed, with a message to you listing what is still open. This stops an endless loop when a requirement cannot be met, or when you told the agent to do only part of the work. The count resets once the specs pass |
| CodeOS not installed | The hook does not block; it shows a warning instead |
| Tests are slow | The hook has a 600 s timeout, set in `hooks/hooks.json` |
| A spec nobody touched is failing | It is not checked, so old failures do not block unrelated work |

### When you limit the scope

If you say "fix only R-001", the agent will usually follow you and not the hook. The hook still
blocks up to 3 times, and the agent explains each time why it stops. That costs a few turns.
Either accept it, or ask for the whole spec.

## The MCP tools

Both tools take an optional `spec` (an id like `login` or a path like `specs/login.md`) and an
optional `root` (a folder in the project; defaults to the session's project).

**`spec_read`** does not run anything:

```
specs/login.md

# Login

- R-001: A wrong password returns 401.
- R-002: The right password returns 200.
- R-003: 5 wrong passwords in a row lock the user ...

Linked tests:
  R-001  TestWrongPassword login_test.go:6
  R-002  TestRightPassword login_test.go:13
  R-003  no test
```

Without `spec`, it lists the specs: `login  Login  3 requirements  (specs/login.md)`.

**`spec_status`** runs the tests and returns the same report as `specos check`. Without `spec`,
it checks every spec.

## Troubleshooting

| Symptom | Check |
|---|---|
| The agent never mentions specs | Is `specos` on the `PATH` Claude Code sees? Run `specos --version` in the same shell. Is there a `specs/` folder at or above the session's folder? |
| The hook never blocks | Did the agent touch the spec? See the five rules in [Concepts](concepts.md#touched-specs). Run `specos check <spec>` yourself to see whether it passes |
| `codeos not found` | Install CodeOS, or put it on the `PATH` |
| A test shows `codeos test gave no answer` | Run `codeos test <file>:<line>` by hand to see the raw error |
| A requirement shows no test, but you tagged one | Run `specos show <spec>`. Check the tag spelling, and that the file is not ignored by `.gitignore` |
