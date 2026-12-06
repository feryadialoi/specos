# MCP tools

`specos mcp` serves the tools an agent uses to read specs and check its progress.

## Requirements

- R1: spec_read returns a spec's requirements with the tests linked to each, or lists the specs when no spec is given.
- R2: spec_status runs a spec's linked tests and reports each requirement as pass, fail or no test.
