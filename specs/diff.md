# Diff

`specos diff` shows what a change did to the specs and the Bend laws, so a weakened promise is reviewed before it merges.

## Requirements

- R1: Requirements added, changed and removed since the base are listed with their text, a changed one with its old and new text.
- R2: Tagged laws in each LAWS.bend are compared too: a law added, removed, or restated (its statement or its tags changed) is listed, and spacing alone is no change.
- R3: A removed requirement or law, or a restated law, weakens the specs: `specos diff` exits 1 and `--annotate` prints an error for each, unless `--allow-removals` is given, which turns them into warnings and exits 0.
- R4: The base is where the current branch left the given ref (`--base`, default main), and the working tree is compared with it, uncommitted and new files included.
