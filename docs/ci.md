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
      - uses: feryadialoi/specos@main    # or pin a release tag, such as @v0.1.1
```

The action:

1. Downloads the `specos` and `codeos` release binaries for the runner and checks each
   against its SHA-256 sum. CodeOS runs the tests (`go test`, `cargo test`, `pytest`, jest,
   vitest, bun); no language server is needed.
2. Installs [Bend](https://bend-lang.com) when a `LAWS.bend` exists under `bend/`, so the laws
   are proven in CI too.
3. Runs `specos check` in the project root. The log shows each requirement, test and law.

Set up the project's toolchain before it (`actions/setup-go`, `dtolnay/rust-toolchain`,
`actions/setup-python`, `actions/setup-node`), the same as for its own tests.

### Inputs

| Input | Default | What it does |
|---|---|---|
| `specs` | all | Specs to check, separated by spaces, such as `posts feed` |
| `specos-version` | the pinned tag, else latest | The SpecOS release, such as `v0.1.1` |
| `codeos-version` | latest | The CodeOS release that runs the tests |
| `bend` | `auto` | `auto` installs Bend when a `LAWS.bend` exists; `true` or `false` force it |
| `working-directory` | `.` | The project root, where `specs/` lives |

When the action is pinned to a release tag (`@v0.1.1`), it installs that same SpecOS release,
so a rerun of an old commit checks it with the same SpecOS.

## Other CI systems

The same steps in any shell:

```bash
curl -fsSL https://raw.githubusercontent.com/feryadialoi/codeos/main/install.sh | sh -s -- --no-skill --no-mcp
curl -fsSL https://raw.githubusercontent.com/feryadialoi/specos/main/install.sh | sh -s -- --no-plugin
curl -fsSL https://bend-lang.com/install.sh | sh     # only with Bend laws
export PATH="$HOME/.local/bin:$HOME/.bend/bin:$PATH"
specos check
```
