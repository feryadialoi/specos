# Tags

A comment `spec: <spec>.<id>` links a test to a requirement.

## Requirements

- R1: A tag on its own comment line points at the next line that is not blank, a comment, an attribute or a decorator.
- R2: One tag can name several requirements, separated by commas.
- R3: A tag after code on the same line points at that line.
- R4: Text that is not a comment, or a tag without a valid `<spec>.R<n>`, is not a tag.
- R5: A tag on its own comment line at the top of a test's body, right below the line that opens the test (`fn name() {`, `func TestX(t *testing.T) {`, `def test_x():`, `it('x', () => {`), points at that test and takes its name, when the next code line names no test. So a whole-file run settles it, and it does not run a second time on its own.
