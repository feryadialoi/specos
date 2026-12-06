# Hooks

The Claude Code plugin keeps the agent working until the specs it touched are met.

## Requirements

- R1: SessionStart tells the agent which specs exist and how tags and `specos check` work.
- R2: Stop blocks while a spec the agent touched has a failing or untested requirement, and only checks touched specs.
- R3: A spec is touched when the agent read or changed its file, asked for it through the MCP tools, or changed a file holding one of its tags.
- R4: Stop allows the agent to finish when the touched specs pass, or when no spec was touched.
- R5: After 3 blocks in a row Stop lets the agent finish anyway and says why, so it cannot loop forever.
- R6: Running `specos check <spec>` or `specos show <spec>` through Bash touches that spec; `specos check` with no names touches every spec.
- R7: Changing a file in the same folder as a tagged test touches that test's spec.
- R8: A file changed on disk during the session, by any tool (Bash included), touches the specs tagged in its folder, and a changed spec file touches that spec. Files changed before the session started do not count.
