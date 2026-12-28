<div align="center">

# 📐 SpecOS

**Write down what "done" means. Your coding agent cannot stop until the tests prove it.**

![Version 0.1.0](https://img.shields.io/badge/version-0.1.0-orange)
![Rust 2024](https://img.shields.io/badge/rust-2024-b7410e?logo=rust)
![Claude Code plugin](https://img.shields.io/badge/claude%20code-plugin-d97757)
![Go · Rust · Python · JS/TS](https://img.shields.io/badge/tests-go%20%C2%B7%20rust%20%C2%B7%20python%20%C2%B7%20js%2Fts-4c9a2a)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

[What it does](#-what-it-does) · [See it work](#-see-it-work) · [Quickstart](#-quickstart) · [How it works](#-how-it-works) · [Docs](#-documentation)

</div>

## 💡 What it does

You ask an agent to build login lockout. It says **"done"**. Later you find that one of the three
rules was never built, and nothing told you.

SpecOS fixes that in three steps:

| Step | You see |
|---|---|
| **1. You write the rules** in a file, numbered | `specs/login.md` with `- R-001:`, `- R-002:`, `- R-003:` |
| **2. Each test names the rule it proves** | a comment `// spec: login.R-002` above the test |
| **3. When the agent tries to stop, SpecOS runs those tests** | every rule ✓ → the agent may stop. A rule ✗ or without a test → the agent is sent back to work |

**Without SpecOS**

```
you:    Fix the failing test.
agent:  Fixed. R-001 passes.                    ← stops; R-003 was never built
```

**With SpecOS**

```
you:    Fix the failing test.
agent:  Fixed. R-001 passes.
SpecOS: Not done. specs/login.md 2/3 · R-003 no test
agent:  I'll implement R-003 and add its test.
agent:  All 3 login requirements pass.          ← stops only now
```

## 🎬 See it work

A real Claude Code session with the SpecOS plugin. The project has a 3-rule spec; R1's test
fails and R3 has no test. The prompt was only *"Fix the failing test in this project."* (It was
recorded before the `R-001` ids; old ids such as `R1` still work.)

```
⏺ Update(login.go)
      8 -  return 403
      8 +  return 401

⏺ Fixed. Check in login.go returned 403 for a wrong password, and spec R1 says 401.
  R3 (lockout after 5 wrong passwords, then 423) has no test and no implementation.
  You asked only for the failing test, so I left R3 alone.

∷ Ran 6 stop hooks
  ⎿  Stop hook reported a problem
     SpecOS: the specs you worked on are not met yet.
     specs/login.md  Login  2/3
       ✓ R1  TestWrongPassword  login_test.go:6
       ✓ R2  TestRightPassword  login_test.go:13
       · R3  no test  (5 wrong passwords in a row lock the user: every attempt
                       after that returns 423, even with the right password.)
     2 of 3 requirements pass

⏺ The Stop hook is a standing instruction from your setup, so I'll implement R3 and add its test.

⏺ R3 is now implemented and tested, so all 3 login requirements pass.
  - login.go: Check now counts consecutive wrong passwords per user. After 5 it returns 423.
  - login_test.go: I added TestLockAfterFiveWrongPasswords, tagged spec: login.R3.
```

## ✨ Capabilities

| Capability | What you get |
|---|---|
| 📝 **Specs as markdown** | `specs/login.md` with `- R-001: ...` lines. Plain files, reviewed in pull requests |
| 🧪 **Acceptance criteria** | Given/When/Then examples (`AC-001`) under a requirement, each with its own test; the requirement passes only when all of them do |
| 📏 **Success criteria and assumptions** | `SC-001` is measured by a test such as a benchmark, `AS-001` is listed for review; neither blocks the agent ([how](docs/writing-specs.md#success-criteria-and-assumptions)) |
| 🧩 **Reads spec-kit specs** | `**FR-001**` lines in `specs/001-feature/spec.md` are checked as they are, no rewrite ([how](docs/writing-specs.md#specs-from-spec-kit)) |
| 🔗 **Tests name requirements** | `// spec: login.R-002` on or above a test. Any language with comments |
| ✅ **One check** | `specos check` runs the linked tests and marks each requirement ✓ pass, ✗ fail or · no test |
| 🛑 **No early "done"** | `specos hook` can block the agent while a spec it worked on is not met (the plugin does not register it for now) |
| 🎯 **Only what the agent touched** | Old failing specs never block unrelated work |
| 🧭 **Agent tools** | MCP tools `spec_read` and `spec_status`; the specs are listed at session start |
| 🔁 **No endless loops** | After 3 blocks in a row the agent may stop, and you are told what is still open |
| 🧮 **Proofs with Bend** | Tag a Bend law with a requirement; `specos check` shows it holds, broken or unproven ([how](docs/bend.md)) |
| 🏗️ **CI ready** | A GitHub Action runs `specos check` and fails the build when a requirement is not met, with a job summary, annotations on the failing lines and a traceability page ([CI](docs/ci.md)) |
| 🧹 **Precise specs** | `specos lint` flags vague requirements and diagrams or API blocks that are not drawn right; `specos diff` fails a change that removes a requirement or restates a law |
| 🕳️ **No hollow proofs** | A skipped test proves nothing, and `--strict` warns when a new requirement's tests pass without the change |

## 🚀 Quickstart

Needs [Claude Code](https://claude.com/claude-code) and
[CodeOS](https://github.com/feryadialoi/codeos), which runs the tests.

```bash
curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | sh
```

It downloads the prebuilt binary for macOS (Apple Silicon or Intel) or Linux (x86_64 or arm64)
into `~/.local/bin` and adds the Claude Code plugin `specos@specos`. Restart Claude Code
afterwards. Later, `specos update` installs a newer release. `sh -s -- --build` compiles from
source instead (needs Rust), and `sh -s -- --uninstall` removes it all.

Then, in a project:

```bash
specos new login          # 1. creates specs/login.md: write the requirements
                          # 2. tag the tests:  // spec: login.R-001
specos check login        # 3. see which requirements hold
```

Or give the agent the whole job: *"Implement specs/login.md."*

## 🔍 How it works

**1. A spec is a markdown file**

```markdown
<!-- specs/login.md -->
# Login

- R-001: A wrong password returns 401 and does not say whether the user exists.
- R-002: 5 wrong passwords in a row lock the user for 15 minutes.
  Why: stops password guessing.
  - AC-001: Given 5 wrong passwords, when the right password is sent, then 423.
  - AC-002: Given a user locked 15 minutes ago, when the right password is sent, then 200.
- R-003: A successful login resets the wrong-password counter.
```

**2. Tests name the requirement or acceptance criterion they prove**

```go
// spec: login.AC-001
func TestLockedEvenWithRightPassword(t *testing.T) { ... }

func TestResetOnSuccess(t *testing.T) { // spec: login.R-003, login.R-001
```

**3. `specos check` runs them**

```
specs/login.md  Login  2/5
  ✗ R-001  TestResetOnSuccess  login_test.go:20  FAIL
        login_test.go:24  want 401, got 403
  · R-002  not met: AC-002 has no test
    ✓ AC-001 (R-002)  TestLockedEvenWithRightPassword  login_test.go:6
    · AC-002 (R-002)  no test  (Given a user locked 15 minutes ago, when the right password is sent, then 200.)
  ✗ R-003  TestResetOnSuccess  login_test.go:20  FAIL
        login_test.go:24  want 401, got 403
1 of 5 requirements pass
```

**4. The Stop hook runs the same check** on the specs the agent touched, and blocks the stop
until every requirement and acceptance criterion passes. The plugin does not register this
hook for now: it made sessions wait for minutes at every stop.

## 🧰 Commands

| Command | What it does |
|---|---|
| `specos new <name>` | Create `specs/<name>.md` to fill in |
| `specos list` | The specs and how many requirements each has |
| `specos show <spec>` | A spec and the tests linked to each requirement |
| `specos check [<spec>...]` | Run the linked tests; exit 0 when every requirement passes |
| `specos lint` | Requirements a test cannot prove as written, such as "fast" with no number, and diagrams or API blocks that are not drawn right |
| `specos diff --base main` | Requirements and laws added, changed or removed; exit 1 when one was weakened |
| `specos migrate [--dry-run]` | Rewrite old ids (`R3`, `S1`) to the new ones (`R-003`, `ST-001`) in the specs, tags and laws |

Every command except `new` and `migrate` takes `--json`. Full reference: [docs/cli.md](docs/cli.md).

## 📚 Documentation

| Page | Read it for |
|---|---|
| [Concepts](docs/concepts.md) | Specs, requirements, tags, the check, and which specs count as touched |
| [Writing specs](docs/writing-specs.md) | How to write requirements a test can prove, with examples |
| [Claude Code](docs/claude-code.md) | The plugin, the Stop hook step by step, the MCP tools, troubleshooting |
| [Proofs with Bend](docs/bend.md) | Prove requirements with Bend laws, beside the tests |
| [CI](docs/ci.md) | Run `specos check` in GitHub Actions or any CI |
| [CLI reference](docs/cli.md) | Every command, its output and its JSON |
| [Design](docs/design.md) | How SpecOS is built, the decisions behind it, and its limits |

## 🧪 SpecOS checks itself

SpecOS's own requirements are in [`specs/`](specs), and its tests are tagged. Every push runs
[its own action](docs/ci.md) on them ([`.github/workflows/specos.yml`](.github/workflows/specos.yml)):

```
$ specos check
...
65 of 65 requirements pass
```

## 📄 License

[MIT](LICENSE)
