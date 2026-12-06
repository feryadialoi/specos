# Tags

A comment `spec: <spec>.<id>` links a test to a requirement.

## Requirements

- R1: A tag on its own comment line points at the next line that is not blank, a comment, an attribute or a decorator.
- R2: One tag can name several requirements, separated by commas.
- R3: A tag after code on the same line points at that line.
- R4: Text that is not a comment, or a tag without a valid `<spec>.R<n>`, is not a tag.
