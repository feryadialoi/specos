# Bend laws

A requirement can be proven with Bend as well as tested. `bend/<spec>/LAWS.bend` states
the laws (the person writes them), `model.bend` holds the model they talk about, and
`PROOF.bend` proves them (the agent writes both).

## Requirements

- R1: `specos check` runs `bend PROOF.bend --check-only` once per folder holding a tagged LAWS.bend, and a law tagged with a requirement counts like a test: the requirement passes only when the law holds.
- R2: Each law shows as holds, broken, unproven or not checked; a broken law shows Bend's expected and observed terms.
- R3: SpecOS names the unproven laws itself by reading PROOF.bend, since Bend only counts them.
- R4: When a LAWS.bend changed during the session, Stop tells the user once per change, because the laws are the user's.
- R5: SessionStart explains Bend to the agent only when the project has a LAWS.bend.
- R6: A law for a spec that sits under another spec's folder in `bend/` is reported as a problem.
