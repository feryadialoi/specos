# Writing specs

A good spec is short, and every requirement in it can be proven by a test. This page shows how
to get there.

## Start a spec

```bash
specos new login            # specs/login.md
specos new auth/reset       # specs/auth/reset.md
```

The file has a filled-in example of every part a design can have, each as a block that GitHub or
MarkdownOS draws:

| Part | Block |
|---|---|
| Systems | ```` ```mermaid ```` `C4Context` |
| Deployment | ```` ```mermaid ```` `C4Deployment` |
| Data | ```` ```mermaid ```` `erDiagram` |
| Flows | ```` ```mermaid ```` `sequenceDiagram` |
| Decisions | ```` ```mermaid ```` `flowchart` |
| States | ```` ```mermaid ```` `stateDiagram-v2` |
| API | ```` ```openapi ```` and an ```` ```http ```` message |
| Requirements, success criteria, assumptions | list items with ids |

Fill in the parts that fit and delete the rest: most features need two or three diagrams, not
all of them. `specos lint` reports an example nobody filled in, a diagram drawn with text arrows,
and a block that would not be drawn right. It cannot tell whether a diagram says the right thing,
so look at it drawn (`mdos <file>` or `codeos preview <file>`) next to the requirements.

## The ids

Every part of a spec that something proves or that a reviewer must see has an id: a kind, a
hyphen and three digits.

| Id | Kind | Written as | Blocks the agent |
|---|---|---|---|
| `R-001` | requirement | `- R-001: ...` | yes |
| `AC-001` | acceptance criterion | `- AC-001: Given ..., when ..., then ...`, indented under a requirement | yes |
| `ST-001` | state transition | `%% ST-001` in a Mermaid state diagram | yes |
| `FL-001` | flow | `%% FL-001: ...` in a Mermaid sequence diagram | yes |
| `IN-001` | integration | `%% IN-001` in a Mermaid C4 diagram | yes |
| `API-001` | API operation or response | `# API-001` in an OpenAPI block | yes |
| `SC-001` | success criterion | `- SC-001: ...` | no: shown as measured or not |
| `AS-001` | assumption | `- AS-001: ...` | no: listed, never tested |

Zero-padded ids sort in order and grep cleanly: `R-002` comes before `R-010`, and searching for
`R-001` does not also find `R-010`.

Specs written before this format use `R1`, `S1`, `F1`, `I1` and `A1`. They keep working, and a
spec may hold both kinds (`R1` and `R-001` are different ids). `specos migrate` rewrites them;
see [Moving to the new ids](#moving-to-the-new-ids).

## One requirement, one observable behavior

Each requirement should describe something a test can observe from outside: a return value, a
status code, a row in a table, a message. If you cannot imagine the assertion, the requirement is
too vague.

| Too vague | Testable |
|---|---|
| Login is secure. | A wrong password returns 401 and does not say whether the user exists. |
| Lock abusive users. | 5 wrong passwords in a row lock the user: every attempt after that returns 423, even with the right password. |
| Search is fast. | A search over 10,000 products answers within 200 ms on the CI runner. |
| Handle errors well. | When the payment provider times out, the order stays `pending` and the user sees "Payment is taking longer than usual". |

Use numbers instead of adjectives: "5 attempts", "15 minutes", "200 ms", "at most 3 retries".
`specos lint` reports a vague word with no number.

## Acceptance criteria: the examples a requirement must meet

A requirement states the rule. Acceptance criteria are concrete examples of it, written as
Given/When/Then, the same shape spec-kit and Gherkin use. Indent them under their requirement:

```markdown
- R-003: 5 wrong passwords in a row lock the user.
  Why: stops password guessing.
  - AC-001: Given 5 wrong passwords, when the right password is sent, then 423.
  - AC-002: Given 4 wrong passwords, when the right password is sent, then 200 and the count resets.
  - AC-003: Given a locked user, when any password is sent, then 423.
```

Each criterion is proven by its own tagged test, in the project's usual test runner. No Gherkin
runner is needed: Given/When/Then is there to make the example plain to people.

```go
// spec: login.AC-001
func TestLockedEvenWithRightPassword(t *testing.T) { ... }
```

`R-003` passes only when every criterion under it passes, and every test tagged on `R-003` itself
too. So an agent cannot test the easy case and skip the hard one:

```
  · R-003  not met: AC-003 has no test
    ✓ AC-001 (R-003)  TestLockedEvenWithRightPassword  login_test.go:12
    ✓ AC-002 (R-003)  TestFourThenRight  login_test.go:20
    · AC-003 (R-003)  no test  (Given a locked user, when any password is sent, then 423.)
```

A criterion belongs to the requirement it is indented under. One under no requirement is reported
as a problem. Criteria are numbered across the spec (`AC-001`, `AC-002`, ... for every
requirement), so moving one to another requirement keeps its id.

## Why: the reason behind a requirement

An indented `Why:` line under a requirement records its reason. It is not part of the
requirement's text, so a test does not have to prove it, but `specos show` and the report show
it. A reviewer who wonders whether a rule still matters reads it there.

## Success criteria and assumptions

Some lines in a spec are not behavior a unit test can prove:

```markdown
## Success criteria

- SC-001: Sign in answers in under 200 ms at p95.
- SC-002: 90% of users sign in on the first try.

## Assumptions

- AS-001: The existing users table is reused.
- AS-002: Mobile apps are out of scope for v1.
```

**A success criterion** is an outcome you measure. When a test can measure it, such as a
benchmark for `SC-001`, tag the test with it: `specos check` shows it as measured, failing or not
measured. It never blocks the agent and never fails the check, because many criteria (`SC-002`)
can only be checked in production. In CI a failing one is a warning.

**An assumption** is something the spec takes as true. Nothing proves it, so a tag naming one is
reported as a problem. Its value is in review: `specos diff` warns when one is changed or
removed, so a quiet change such as "mobile is now in scope" shows up in the pull request.

## Keep requirements independent

If a requirement says "and", ask whether it is two rules. Two rules that can fail separately are
two requirements, so the report tells you which one broke.

```markdown
- R-002: 5 wrong passwords in a row lock the user and send an email.     ← two rules

- R-002: 5 wrong passwords in a row lock the user.
- R-003: Locking a user sends them an email with an unlock link.
```

## Write down the edges you care about

An agent will make choices the spec does not cover. The demo in the README shows one: the agent
noted that its lock "never expires and is lost on restart, because the spec doesn't say
otherwise". If that matters, it is a requirement:

```markdown
- R-004: A lock ends after 15 minutes.
- R-005: Locks survive a server restart.
```

A question nobody has answered yet can stay in the text as `[NEEDS CLARIFICATION: ...]`, as
spec-kit writes it. `specos lint` reports it, since no test can prove the requirement until a
person answers.

## Never renumber

Tags in tests name requirements by id. If you renumber, `login.R-003` silently starts pointing at
a different rule. When a requirement is dropped, delete its line and leave a gap: R-001, R-002,
R-004. `specos check` reports any tag left pointing at the deleted id, and `specos diff` fails
the pull request until the removal is allowed.

## Tag the test that proves it

Put the tag right above the test, or after the code on the test's first line:

```go
// spec: login.R-002
func TestLockAfterFiveWrongPasswords(t *testing.T) { ... }
```

```python
# spec: login.R-001
def test_wrong_password_hides_user(client):
    ...
```

```rust
// spec: login.AC-002
#[test]
fn success_resets_counter() { ... }
```

```ts
test("locks after five wrong passwords", async () => { // spec: login.R-002
```

A test that proves two ids can name both: `// spec: login.AC-001, login.AC-003`. An id can have
several tests; it passes only when all of them pass.

## Check your work

```bash
specos show login     # the spec and which tests are linked, without running them
specos check login    # run them
specos lint login     # requirements a test cannot prove as written
```

Aim for every requirement and acceptance criterion marked ✓. A `·` (no test) is one nobody proves
yet.

## Specs and agents

When an agent works with SpecOS (see [Claude Code](claude-code.md)), the spec is the contract:

- The agent may not finish while a spec it touched has a failing or untested requirement or
  acceptance criterion. Success criteria and assumptions never hold it back.
- The agent is told not to change a spec on its own. If it thinks a requirement is wrong, it
  asks you.
- So write the spec before you ask for the work. "Implement specs/login.md" is a complete task.

## A spec as a TRD: diagrams and the API

A real feature is designed with more than a list. A spec can carry the same diagrams a TRD does,
written as fenced blocks so GitHub (and MarkdownOS) draws them. Where a diagram makes a claim a
test can prove, give it an id, and SpecOS counts it as a requirement like `R-001`.

| Part | Block | Id | Example | Proven by |
|---|---|---|---|---|
| State machine | ```` ```mermaid ```` `stateDiagram-v2` | `ST` | `%% ST-002` on the line above `Pending --> Published: approved` | a test per transition |
| Feature flow | ```` ```mermaid ```` `sequenceDiagram` | `FL` | `%% FL-001: create a post` | one test that walks the whole flow |
| Integration | ```` ```mermaid ```` `C4Context` / `C4Container` | `IN` | `%% IN-001` above `Rel(api, mod, "checks each post", "HTTP")` | a contract test against the other system or its stand-in |
| API | ```` ```openapi ```` (YAML) | `API` | `'404': { description: No such post }  # API-004` | a test that sends the request |
| Data | ```` ```mermaid ```` `erDiagram` | none | entities, keys, field rules | reference; put field rules a test can check in `R-` lines |

```markdown
## States

```mermaid
stateDiagram-v2
  %% ST-001
  [*] --> Pending: create
  %% ST-002
  Pending --> Published: moderation approves
```

## API

```openapi
openapi: 3.1.0
info: { title: Posts, version: 1.0.0 }
paths:
  /posts:
    post:                                     # API-001
      responses:
        '201': { description: Created }       # API-002
        '400': { description: Body too long } # API-003
```
```

The OpenAPI block must start with `openapi` and `info`, because viewers such as MarkdownOS refuse to render it without them. SpecOS reads the ids either way.

Mermaid comments must sit on their own line, so the id goes on the line above the diagram line it
names; that line becomes the requirement's text. `%% FL-001: text` gives the text itself, which
suits a sequence diagram whose flow is many lines. In OpenAPI the `# API-001` comment goes after
the operation or response, and its text is built from the path, the method, the status and the
description.

`specos check` lists them with the rest:

```
specs/posts.md  Posts  9/11
  ✓ R-001  TestBodyTooLong  posts_test.go:40
  ✓ ST-002  TestApprovePublishes  posts_test.go:61
  · ST-003  no test  (Pending --> Rejected: moderation refuses)
  ✓ API-003  TestCreateTooLong  api_test.go:12
```

The ids are never renumbered, the same as `R-` ids, and tags name them the same way:
`// spec: posts.ST-002`.

## Specs from spec-kit

A project that writes its specs with [GitHub spec-kit](https://github.com/github/spec-kit) needs
no rewrite. SpecOS reads spec-kit's lines as they are:

| spec-kit writes | SpecOS reads it as |
|---|---|
| `- **FR-001**: System MUST ...` | a requirement `FR-001` |
| `- **SC-001**: ...` | a success criterion `SC-001` |
| `specs/001-login/spec.md` | the spec `001-login` (its `plan.md` and `tasks.md` have no ids and are skipped) |
| `[NEEDS CLARIFICATION: ...]` | a `specos lint` finding |

Tag the tests with the folder's name: `// spec: 001-login.FR-001`. The Stop hook and the CI check
then hold an agent to spec-kit's requirements the same way as to SpecOS's own.

## Moving to the new ids

`specos migrate` rewrites old ids to new ones with the same number, in the spec, in every tag
naming them and in LAWS.bend tags:

| Old | New |
|---|---|
| `R3` | `R-003` |
| `S1` | `ST-001` |
| `F1` | `FL-001` |
| `I1` | `IN-001` |
| `A1` | `API-001` |

```bash
specos migrate --dry-run      # print every change, write nothing
specos migrate                # every spec
specos migrate login posts    # only these
```

It stops without writing anything when a new id would clash with one the spec already has.
Mentions of an id in prose (such as "see R3") are left as they are.
