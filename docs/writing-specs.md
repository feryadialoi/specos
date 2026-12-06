# Writing specs

A good spec is short, and every requirement in it can be proven by one test. This page shows how
to get there.

## Start a spec

```bash
specos new login            # specs/login.md
specos new auth/reset       # specs/auth/reset.md
```

The file starts as:

```markdown
# Login

What this feature is for, in a sentence or two.

## Requirements

- R1: 
- R2: 
```

Fill in the purpose, then the requirements. Delete the empty ones you do not need.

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

## Keep requirements independent

If a requirement says "and", ask whether it is two rules. Two rules that can fail separately are
two requirements, so the report tells you which one broke.

```markdown
- R2: 5 wrong passwords in a row lock the user and send an email.     ← two rules

- R2: 5 wrong passwords in a row lock the user.
- R3: Locking a user sends them an email with an unlock link.
```

## Write down the edges you care about

An agent will make choices the spec does not cover. The demo in the README shows one: the agent
noted that its lock "never expires and is lost on restart, because the spec doesn't say
otherwise". If that matters, it is a requirement:

```markdown
- R4: A lock ends after 15 minutes.
- R5: Locks survive a server restart.
```

## Never renumber

Tags in tests name requirements by id. If you renumber, `login.R3` silently starts pointing at a
different rule. When a requirement is dropped, delete its line and leave a gap: R1, R2, R4.
`specos check` reports any tag left pointing at the deleted id.

## Tag the test that proves it

Put the tag right above the test, or after the code on the test's first line:

```go
// spec: login.R2
func TestLockAfterFiveWrongPasswords(t *testing.T) { ... }
```

```python
# spec: login.R1
def test_wrong_password_hides_user(client):
    ...
```

```rust
// spec: login.R3
#[test]
fn success_resets_counter() { ... }
```

```ts
test("locks after five wrong passwords", async () => { // spec: login.R2
```

A test that proves two requirements can name both: `// spec: login.R1, login.R3`. A requirement
can have several tests; it passes only when all of them pass.

## Check your work

```bash
specos show login     # the requirements and which tests are linked, without running them
specos check login    # run them
```

Aim for every requirement marked ✓. A `·` (no test) is a requirement nobody proves yet.

## Specs and agents

When an agent works with SpecOS (see [Claude Code](claude-code.md)), the spec is the contract:

- The agent may not finish while a spec it touched has a failing or untested requirement.
- The agent is told not to change a spec on its own. If it thinks a requirement is wrong, it
  asks you.
- So write the spec before you ask for the work. "Implement specs/login.md" is a complete task.

## A spec as a TRD: diagrams and the API

A real feature is designed with more than a list. A spec can carry the same diagrams a TRD does,
written as fenced blocks so GitHub (and MarkdownOS) draws them. Where a diagram makes a claim a
test can prove, give it an id, and SpecOS counts it as a requirement like `R1`.

| Part | Block | Id | Example | Proven by |
|---|---|---|---|---|
| State machine | ```` ```mermaid ```` `stateDiagram-v2` | `S` | `%% S2` on the line above `Pending --> Published: approved` | a test per transition |
| Feature flow | ```` ```mermaid ```` `sequenceDiagram` | `F` | `%% F1: create a post` | one test that walks the whole flow |
| Integration | ```` ```mermaid ```` `C4Context` / `C4Container` | `I` | `%% I1` above `Rel(api, mod, "checks each post", "HTTP")` | a contract test against the other system or its stand-in |
| API | ```` ```openapi ```` (YAML) | `A` | `'404': { description: No such post }  # A4` | a test that sends the request |
| Data | ```` ```mermaid ```` `erDiagram` | none | entities, keys, field rules | reference; put field rules a test can check in `R` lines |

```markdown
## States

```mermaid
stateDiagram-v2
  %% S1
  [*] --> Pending: create
  %% S2
  Pending --> Published: moderation approves
```

## API

```openapi
paths:
  /posts:
    post:                                     # A1
      responses:
        '201': { description: Created }       # A2
        '400': { description: Body too long } # A3
```
```

Mermaid comments must sit on their own line, so the id goes on the line above the diagram line it
names; that line becomes the requirement's text. `%% F1: text` gives the text itself, which suits
a sequence diagram whose flow is many lines. In OpenAPI the `# A1` comment goes after the operation
or response, and its text is built from the path, the method, the status and the description.

`specos check` lists them with the rest:

```
specs/posts.md  Posts  9/11
  ✓ R1  TestBodyTooLong            posts_test.go:40
  ✓ S2  TestApprovePublishes       posts_test.go:61
  ✗ S3  no test  (Pending --> Rejected: moderation refuses)
  ✓ A3  TestCreateTooLong          api_test.go:12
```

The ids are never renumbered, the same as `R` ids, and tags name them the same way:
`// spec: posts.S2`.
