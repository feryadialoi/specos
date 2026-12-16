# Concepts

SpecOS has four ideas: specs, requirements, tags and the check. This page defines each one and
the rules that connect them.

## Spec

A spec is a markdown file under the project's `specs/` folder. It describes one feature.

```markdown
<!-- specs/login.md -->
# Login

Users sign in with a password. Repeated wrong passwords lock the account.

## Requirements

- R-001: A wrong password returns 401 and does not say whether the user exists.
- R-002: 5 wrong passwords in a row lock the user for 15 minutes.
  Why: stops password guessing.
  - AC-001: Given 5 wrong passwords, when the right password is sent, then 423.
  - AC-002: Given a user locked 15 minutes ago, when the right password is sent, then 200.
- R-003: A successful login resets the wrong-password counter.

## Success criteria

- SC-001: Sign in answers in under 200 ms at p95.

## Assumptions

- AS-001: The existing users table is reused.
```

| Part | Rule |
|---|---|
| **Id** | The path under `specs/` without `.md`. `specs/login.md` is `login`; `specs/auth/reset.md` is `auth/reset`; a spec-kit `specs/001-login/spec.md` is `001-login` |
| **Title** | The first `# ` heading. Without one, the title is the id |
| **Prose** | Anything that is not a requirement line is free text for people: context, examples, open questions |
| **Not a spec** | A markdown file under `specs/` with no requirement lines (a `README.md`, for example) is ignored |

The project root is the nearest folder, at or above the current folder, that holds a `specs/`
folder. All paths SpecOS prints are relative to that root.

## Requirement

A requirement is a list item that starts with an id `R-<number>` and a colon:

```markdown
- R-002: 5 wrong passwords in a row lock the user for 15 minutes.
* R-003: A successful login resets the wrong-password counter,
  including after a lock has expired.
```

- An id is a kind, a hyphen and three or more digits: `R-001`. Older specs use `R1`, which
  still works; `R1` and `R-001` are different ids.
- `-` and `*` bullets both work. spec-kit's bold form `- **FR-001**: ...` is a requirement too.
- Indented lines below a requirement continue its text, until a blank line or a new bullet. An
  indented `Why:` line is its reason, shown by `specos show` and the report, not part of its
  text.
- Ids are unique within a spec. An id used twice is reported as a problem and fails the check.
- Ids are never renumbered. If R-002 is dropped, R-003 stays R-003, so tags in tests keep
  pointing at the right rule.

**Acceptance criteria.** An `AC-001` item indented under a requirement is an example it must
meet, written as Given/When/Then. It is checked like a requirement, by its own tagged tests, and
the requirement passes only when every one of its criteria passes. An `AC-` item under no
requirement is a problem.

**Diagram and API ids.** `%% ST-001`, `%% FL-001` and `%% IN-001` in Mermaid blocks and
`# API-001` in OpenAPI blocks are requirements too (older specs: `S1`, `F1`, `I1`, `A1`).

**Success criteria and assumptions.** `- SC-001: ...` is a success criterion: a tagged test such
as a benchmark measures it, and it is shown as measured, failing or not measured, but it never
counts toward the check. `- AS-001: ...` is an assumption: listed, never tested, and a tag naming
one is a problem.

See [Writing specs](writing-specs.md) for how to write requirements that a test can prove.

## Tag

A tag is a comment `spec: <spec>.<requirement>` that links a test to a requirement.

```go
// spec: login.R-002
func TestLockAfterFiveWrongPasswords(t *testing.T) { ... }
```

**Where the tag points.** SpecOS turns each tag into a place, `file:line`, that the test runner
can run:

| Tag position | Test line |
|---|---|
| On its own comment line | The next line that is not blank, a comment, an attribute (`#[test]`) or a decorator (`@pytest.mark...`) |
| After code on the same line | That line |

```rust
// spec: login.R-001       ← tag
#[test]                    ← skipped (attribute)
fn hides_unknown_user() {  ← test line
```

```ts
test("locks after five", () => { // spec: login.R-002   ← tag and test line
```

**Syntax.**

- Comment markers: `//`, `///`, `#`, `--`, `/* ... */` and `*` (inside a block comment).
- One tag can name several requirements: `// spec: login.R-001, login.AC-002`.
- Nested spec ids work: `// spec: auth/reset.R-002`.
- A `spec:` inside a string literal is not a tag (SpecOS checks for an unclosed `"` or
  `` ` `` before the comment marker).

**Which files are scanned.** Every text file in the project except: files ignored by
`.gitignore`, hidden files and folders, `target/`, `node_modules/`, `vendor/`, the `specs/`
folder, markdown files and files over 1 MiB.

**Unknown tags.** A tag that names a spec or requirement that does not exist (a typo, or a
requirement that was removed) is reported and fails the check:

```
! login_test.go:40  spec: login.R-009 names no requirement
```

## Check

`specos check` runs every test linked to a spec and gives each requirement one status:

| Status | Mark | Meaning |
|---|---|---|
| `pass` | ✓ | It has at least one linked test, and every linked test passed |
| `fail` | ✗ | At least one linked test failed or could not run |
| `no_test` | · | No test is tagged with it |

A requirement with acceptance criteria also needs each of them to pass, and the output names the
criteria that do not (`not met: AC-002 has no test`).

The check as a whole passes (exit code 0) only when every requirement and acceptance criterion
passes, no tag is unknown and no spec has a problem. Success criteria are shown under the spec as
measured, failing or not measured, and never change the result.

**How tests run.** Each test place runs once through `codeos test <file>:<line> --json`
([CodeOS](https://github.com/feryadialoi/codeos)), which picks the project's own tool:

| Language | Runs |
|---|---|
| Rust | `cargo test <name>` |
| Go | `go test ./<dir> -run '^Name$'` |
| Python | `python3 -m pytest file::test` |
| JS/TS | the project's `vitest`, `jest`, Playwright or `bun test`, through its `package.json` script |

A test linked to several requirements still runs once. Up to 4 tests run at the same time.

## Touched specs

The Claude Code Stop hook does not check every spec in the project, only the ones the agent
**touched** in the current session. A spec is touched when the agent:

1. read or changed the spec file (`Read`, `Edit`, `Write`),
2. called `spec_read` or `spec_status` on it,
3. ran `specos check <spec>` or `specos show <spec>` through Bash (`specos check` with no
   names touches every spec), or
4. changed a file (`Edit`, `Write`, `MultiEdit`, `NotebookEdit`) in the same folder as a test
   tagged with it, when that test's file uses the changed file, or
5. changed a file on disk in any other way (`cat > file`, `sed -i`, a script) in the same
   folder as a test tagged with it, again when the test's file uses it, or changed the spec
   file that way.

Rule 4 catches the common case where an agent fixes `login.go` without ever opening the spec:
`login.go` sits next to `login_test.go`, which holds `login` tags.

A test's file uses a changed file when it is that file, or when its source says so:

| Language | The test's file uses `lsp` when it |
|---|---|
| Rust | declares or names the module: `mod lsp;`, `lsp::`, or `lsp` in a `use` |
| TypeScript, JavaScript | imports it by a relative path: `'./lsp'`, `'./lsp.js'`, `require('../src/lsp')` |
| Python | has an `import` or `from` line naming `lsp` |

Every other case counts the whole folder: Go (a folder is one package), any other language,
a test in another language than the changed file, and a folder's root file (`main.rs`,
`lib.rs`, `mod.rs`, `build.rs`, `__init__.py`). So in a Rust crate with all its tests in
`src/`, an edit to `src/lsp.rs` touches only the specs whose tests sit in files that use `lsp`.

**Passes are remembered.** At each Stop, a test that passes is remembered under a hash of its
test file and of every file changed this session (`$TMPDIR/specos/<session>.passes.json`). A
later Stop of the same session does not run it again while that hash is the same, so a Stop
with no new edits answers at once. Failures are never remembered. The memory belongs to one
session because the hash leans on the session's snapshot: every file outside the changed list
is as it was when the session started.

Rules 1 to 4 are read from the Claude Code transcript. Rule 5 works from the files themselves:
when the session starts, SessionStart records the size and modification time of every project
file, and Stop compares them. Files changed before the session started do not count, and a
resumed or compacted session keeps its first record.
