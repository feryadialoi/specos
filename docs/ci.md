# CI

`specos check` is the gate: it exits 0 only when every requirement passes, and 1 when one does
not. The SpecOS GitHub Action installs everything it needs and runs it, so a pull request
fails when a requirement is not met.

## GitHub Actions

```yaml
# .github/workflows/specos.yml
name: specos
on: [push, pull_request]

jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-go@v5        # the project's own toolchain: the tests run with it
        with:
          go-version-file: go.mod
      - uses: feryadialoi/specos@v0.1.3  # a release tag: a rerun uses the same SpecOS and CodeOS
```

The action:

1. Downloads the `specos` and `codeos` release binaries for the runner and checks each against
   its SHA-256 sum. CodeOS runs the tests (`go test`, `cargo test`, `pytest`, jest, vitest,
   bun); no language server is needed.
2. Installs [Bend](https://bend-lang.com) when a `LAWS.bend` exists under `bend/`, so the laws
   are proven in CI too.
3. Runs `specos lint`: vague requirements show as warnings on the spec lines.
4. On a pull request, runs `specos diff` against its base: the changes to requirements and laws
   go in the job summary, and a removed requirement or law, or a restated law, fails the job.
5. Runs `specos check` once, which writes the job summary, puts annotations on the failing
   lines, and uploads the traceability page and the JSON report as the artifact
   `specos-report`.

Set up the project's toolchain before it (`actions/setup-go`, `dtolnay/rust-toolchain`,
`actions/setup-python`, `actions/setup-node`), the same as for its own tests.

### The same answer on every rerun

Pin the action to a release tag (`@v0.1.3`). It then installs that same SpecOS, and the CodeOS
release that SpecOS was tested with (the `codeos.version` file in this repository), so
rerunning an old commit checks it with the same tools. `@main` follows the latest of both.

### Removing a requirement on purpose

A pull request that removes a requirement or restates a law fails until someone allows it. Let a
label do that, so the approval is visible on the pull request:

```yaml
      - uses: feryadialoi/specos@v0.1.3
        with:
          allow-removals: ${{ contains(github.event.pull_request.labels.*.name, 'spec-removal') }}
```

### Inputs

| Input | Default | What it does |
|---|---|---|
| `specs` | all | Specs to check, separated by spaces, such as `posts feed` |
| `specos-version` | the pinned tag, else latest | The SpecOS release, such as `v0.1.3`; `installed` uses the `specos` already on the PATH |
| `codeos-version` | the one SpecOS was tested with | The CodeOS release that runs the tests |
| `bend` | `auto` | `auto` installs Bend when a `LAWS.bend` exists; `true` or `false` force it |
| `lint` | `warn` | `warn` shows findings as warnings, `fail` fails the job on any, `off` skips it |
| `diff` | `true` | On a pull request, list and gate the changes to requirements and laws |
| `allow-removals` | `false` | Let a pull request remove a requirement or law, or restate a law |
| `strict` | `false` | On a pull request, rerun each new requirement with the changed code as it was at the base, and warn when its tests still pass ([how](cli.md#--strict)) |
| `report` | `true` | Upload the traceability page and JSON as the artifact `specos-report` |
| `working-directory` | `.` | The project root, where `specs/` lives |

## SpecOS's own CI

SpecOS checks itself with this action on every push ([`.github/workflows/specos.yml`](../.github/workflows/specos.yml)),
using the `specos` built from the commit under test. On main, the release workflow starts only
when that check passed, so a release never ships with a requirement unmet.

## Other CI systems

The same steps in any shell:

```bash
curl -fsSL https://raw.githubusercontent.com/feryadialoi/codeos/main/install.sh | sh -s -- --no-skill --no-mcp
curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | sh -s -- --no-plugin
curl -fsSL https://bend-lang.com/install.sh | sh     # only with Bend laws
export PATH="$HOME/.local/bin:$HOME/.bend/bin:$PATH"
specos lint
specos diff --base origin/main      # on a pull request
specos check --html report.html
```
