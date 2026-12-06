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

- R1: A wrong password returns 401 and does not say whether the user exists.
- R2: 5 wrong passwords in a row lock the user for 15 minutes.
- R3: A successful login resets the wrong-password counter.
```

| Part | Rule |
|---|---|
| **Id** | The path under `specs/` without `.md`. `specs/login.md` is `login`; `specs/auth/reset.md` is `auth/reset` |
| **Title** | The first `# ` heading. Without one, the title is the id |
| **Prose** | Anything that is not a requirement line is free text for people: context, examples, open questions |
| **Not a spec** | A markdown file under `specs/` with no requirement lines (a `README.md`, for example) is ignored |

The project root is the nearest folder, at or above the current folder, that holds a `specs/`
folder. All paths SpecOS prints are relative to that root.

## Requirement

A requirement is a list item that starts with an id `R<number>` and a colon:

```markdown
- R2: 5 wrong passwords in a row lock the user for 15 minutes.
* R3: A successful login resets the wrong-password counter,
  including after a lock has expired.
```

- `-` and `*` bullets both work.
- Indented lines below a requirement continue its text, until a blank line or a new bullet.
- Ids are unique within a spec. An id used twice is reported as a problem and fails the check.
- Ids are never renumbered. If R2 is dropped, R3 stays R3, so tags in tests keep pointing at
  the right rule.

See [Writing specs](writing-specs.md) for how to write requirements that a test can prove.

## Tag

A tag is a comment `spec: <spec>.<requirement>` that links a test to a requirement.

```go
// spec: login.R2
func TestLockAfterFiveWrongPasswords(t *testing.T) { ... }
```

**Where the tag points.** SpecOS turns each tag into a place, `file:line`, that the test runner
can run:

| Tag position | Test line |
|---|---|
| On its own comment line | The next line that is not blank, a comment, an attribute (`#[test]`) or a decorator (`@pytest.mark...`) |
| After code on the same line | That line |

```rust
// spec: login.R1          ← tag
#[test]                    ← skipped (attribute)
fn hides_unknown_user() {  ← test line
```

```ts
test("locks after five", () => { // spec: login.R2   ← tag and test line
```

**Syntax.**

- Comment markers: `//`, `///`, `#`, `--`, `/* ... */` and `*` (inside a block comment).
- One tag can name several requirements: `// spec: login.R1, login.R3`.
- Nested spec ids work: `// spec: auth/reset.R2`.
- A `spec:` inside a string literal is not a tag (SpecOS checks for an unclosed `"` or
  `` ` `` before the comment marker).

**Which files are scanned.** Every text file in the project except: files ignored by
`.gitignore`, hidden files and folders, `target/`, `node_modules/`, `vendor/`, the `specs/`
folder, markdown files and files over 1 MiB.

**Unknown tags.** A tag that names a spec or requirement that does not exist (a typo, or a
requirement that was removed) is reported and fails the check:

```
! login_test.go:40  spec: login.R9 names no requirement
```

## Check

`specos check` runs every test linked to a spec and gives each requirement one status:

| Status | Mark | Meaning |
|---|---|---|
| `pass` | ✓ | It has at least one linked test, and every linked test passed |
| `fail` | ✗ | At least one linked test failed or could not run |
| `no_test` | · | No test is tagged with it |

The check as a whole passes (exit code 0) only when every requirement passes, no tag is unknown
and no spec has a problem.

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
   tagged with it, or
5. changed a file on disk in any other way (`cat > file`, `sed -i`, a script) in the same
   folder as a test tagged with it, or changed the spec file that way.

Rule 4 catches the common case where an agent fixes `login.go` without ever opening the spec:
`login.go` sits next to `login_test.go`, which holds `login` tags.

Rules 1 to 4 are read from the Claude Code transcript. Rule 5 works from the files themselves:
when the session starts, SessionStart records the size and modification time of every project
file, and Stop compares them. Files changed before the session started do not count, and a
resumed or compacted session keeps its first record.
