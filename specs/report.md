# Report

`specos check` writes its one report in other shapes too, so CI shows it without a second run.

## Requirements

- R1: `--summary <file>` appends a Markdown summary: the totals first, then each requirement that fails or has no test and why, then every spec folded with each requirement and what proves it.
- R2: `--annotate` prints one GitHub annotation per thing that needs work: an error at the first failure of a failing test, an error at the spec line of a requirement with no test, and a warning at a skipped test.
- R3: `--html <file>` writes a traceability page: each spec, each requirement with its kind (requirement, state, flow, integration or API) and spec line, and the tests and laws that prove it with their results.
- R4: `--json-out <file>` writes the JSON report while the terminal gets the text, all from one run of the tests.
- R5: When the project has Bend laws, every output shows them on their own, passing or not: the text ends with each law, the requirements it proves and its result, the summary opens with a table of them, and the page has a tile for how many hold.
