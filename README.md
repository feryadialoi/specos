<div align="center">

# 📐 SpecOS

**Specs for coding agents: numbered requirements linked to tests, and an agent that cannot stop until they pass.**

![Status: v0.1](https://img.shields.io/badge/status-v0.1-orange)
![Rust 2024](https://img.shields.io/badge/rust-2024-b7410e?logo=rust)
![Claude Code plugin](https://img.shields.io/badge/claude%20code-plugin-d97757)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

[Why SpecOS](#-why-specos) · [Quickstart](#-quickstart) · [How it works](#-how-it-works) · [Commands](#-commands) · [Claude Code](#-claude-code)

</div>

## ✨ Why SpecOS

An agent says "login lockout done", and later you find that one of the three rules was never built.
SpecOS makes each rule a numbered requirement, links each one to the test that proves it, and keeps
the agent working until every requirement it touched has a passing test.

| Capability | What you get |
|---|---|
| 📝 **Specs as markdown** | `specs/login.md` with `- R1: ...` lines. Plain files, reviewed in pull requests |
| 🔗 **Tests name requirements** | A comment `// spec: login.R2` on or above a test links it. Any language with comments |
| ✅ **One check** | `specos check` runs the linked tests and marks each requirement pass, fail or no test |
| 🛑 **No early "done"** | The Stop hook blocks the agent while a spec it read or changed is not met |
| 🧭 **Agent tools** | MCP tools `spec_read` and `spec_status`, and the specs listed at session start |
| 🔁 **No endless loop** | After 3 blocks in a row the agent may stop, and you are told what is still open |

## 🚀 Quickstart

Needs Rust, Claude Code and [CodeOS](https://github.com/feryadialoi/codeos) (it runs the tests).

```bash
curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | bash
```

From a clone: `./install.sh`. To remove: `./install.sh --uninstall`.

Then in a project:

```bash
specos new login      # creates specs/login.md
```

## 🔍 How it works

**1. A spec is a markdown file**

```markdown
<!-- specs/login.md -->
# Login

- R1: A wrong password returns 401 and does not say whether the user exists.
- R2: 5 failed attempts in 10 minutes lock the account for 15 minutes.
- R3: A successful login resets the failed-attempt counter.
```

Indented lines under a requirement continue its text. Specs can sit in folders: `specs/auth/login.md`
is the spec `auth/login`.

**2. Tests name the requirement they prove**

```go
// spec: login.R2
func TestLockAfterFiveFailures(t *testing.T) { ... }

func TestResetOnSuccess(t *testing.T) { // spec: login.R3, login.R1
```

A tag on its own line points at the next code line below it (attributes such as `#[test]` and
decorators such as `@pytest.mark` are skipped). A tag after code points at its own line.
`//`, `#`, `--` and `/* */` comments all work.

**3. `specos check` runs them**

```
specs/login.md  Login  1/3
  ✗ R1  TestWrongPassword  login_test.go:6  FAIL
        login_test.go:8  want 401, got 403
  ✓ R2  TestLockAfterFiveFailures  login_test.go:12
  · R3  no test  (A successful login resets the failed-attempt counter.)
1 of 3 requirements pass
```

Each test runs once through `codeos test <file>:<line>`, which uses the project's own tool (cargo,
go test, pytest, vitest, jest, bun). A tag naming a requirement that does not exist is reported and
fails the check. The exit code is 0 only when everything passes.

## 🧰 Commands

| Command | What it does |
|---|---|
| `specos new <name>` | Create `specs/<name>.md` to fill in |
| `specos list [--json]` | The specs and how many requirements each has |
| `specos show <spec> [--json]` | A spec and the tests linked to each requirement |
| `specos check [<spec>...] [--json]` | Run the linked tests; exit 0 when every requirement passes |
| `specos hook` | The Claude Code hooks (JSON on stdin) |
| `specos mcp` | The MCP server on stdio |

## 🤖 Claude Code

The plugin adds:

| Part | What it does |
|---|---|
| SessionStart hook | Lists the project's specs and explains tags, so the agent knows to use them |
| Stop hook | Finds the specs the agent touched this session (read or changed the spec, called the tools or `specos check`/`specos show` on it, or changed a file in the same folder as one of its tagged tests), runs them, and blocks the stop with the report until they pass |
| `spec_read` | A spec with the tests linked to each requirement, or the list of specs |
| `spec_status` | Runs a spec's tests and reports each requirement |

Specs not touched in the session are never checked by the Stop hook, so an old failing spec does not
block unrelated work. When CodeOS is missing, the hook warns instead of blocking.

## 📄 License

MIT
