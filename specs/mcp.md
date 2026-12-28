# MCP tools

`specos mcp` serves the tools an agent uses to read specs and check its progress.

## Requirements

- R1: spec_read returns a spec's requirements with the tests linked to each, or lists the specs when no spec is given.
- R2: spec_status runs a spec's linked tests and reports each requirement as pass, fail or no test.
- R3: On connecting, an agent is told to start a spec with `specos new`, to draw with Mermaid and OpenAPI blocks, and to lint the spec and look at it drawn before handing it over.
