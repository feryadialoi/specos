# Lint

`specos lint` finds requirements a test cannot prove as written, so specs stay precise enough to check.

## Requirements

- R1: A requirement holding a vague word such as `fast`, `secure`, `easy` or `robust`, and no number, is a finding that names the word; a word in backticks or double quotes is named, not used, and does not count.
- R2: A requirement with no text is a finding.
- R3: An API operation marked with an `A` id is a finding when none of its responses is marked too.
- R4: The spec's own problems, such as an id used twice, are findings; `specos lint` exits 1 when there is any finding, and `--annotate` prints each as a GitHub warning.
