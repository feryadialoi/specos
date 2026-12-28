# Lint

`specos lint` finds requirements a test cannot prove as written, so specs stay precise enough to check.

## Requirements

- R1: A requirement holding a vague word such as `fast`, `secure`, `easy` or `robust`, and no number, is a finding that names the word; a word in backticks or double quotes is named, not used, and does not count.
- R2: A requirement with no text is a finding.
- R3: An API operation marked with an `A` id is a finding when none of its responses is marked too.
- R4: The spec's own problems, such as an id used twice, are findings; `specos lint` exits 1 when there is any finding, and `--annotate` prints each as a GitHub warning.
- R5: Arrows drawn with characters in a code block with no language or a plain one (`text`, `ascii`) are a finding that asks for a Mermaid block; file trees, tables, compiler output and code are not.
- R6: A diagram, OpenAPI or HTTP block still as `specos new` wrote it is a finding until it is filled in or deleted.
- R7: A diagram that is empty, that starts with a type MarkdownOS does not draw, or whose C4 relation names something the diagram never declares is a finding.
- R8: An OpenAPI block is a finding when it is not valid YAML or JSON, lacks `openapi`, `info` or `paths`, has a `$ref` that points to nothing in it, or has a text cut off at an unquoted comma.
