# Hooks

The Claude Code plugin keeps the agent working until the specs it touched are met.

For now the plugin registers no hooks: these requirements describe `specos hook`, which still exists for a hooks file that runs it.

## Requirements

- R1: SessionStart tells the agent which specs exist and how tags and `specos check` work.
- R2: Stop blocks while a spec the agent touched has a failing or untested requirement, and only checks touched specs.
- R3: A spec is touched when the agent read or changed its file, asked for it through the MCP tools, or changed a file holding one of its tags.
- R4: Stop allows the agent to finish when the touched specs pass, or when no spec was touched.
- R5: After 3 blocks in a row Stop lets the agent finish anyway and says why, so it cannot loop forever.
- R6: Running `specos check <spec>` or `specos show <spec>` through Bash touches that spec; `specos check` with no names touches every spec.
- R7: Changing a file in the same folder as a tagged test touches that test's spec, when the test's file uses the changed file (R9).
- R8: A file changed on disk during the session, by any tool (Bash included), touches the specs tagged in its folder as R7 says, and a changed spec file touches that spec. Files changed before the session started do not count.
- R9: A tagged test's file uses a changed file in its folder when it is that file, or: in Rust it declares or names the changed file's module (`mod lsp;`, `lsp::`, or `lsp` in a `use`); in TypeScript and JavaScript it imports the changed file by a relative path; in Python an `import` or `from` line names its module. Any other file, a folder's root file (`main.rs`, `lib.rs`, `mod.rs`, `build.rs`, `__init__.py`), and a test in another language count as used, so Go (one package per folder) and other languages keep the whole folder.
- R10: Stop remembers each test that passed, under a hash of its test file and of every file changed this session, and does not run it again at a later Stop of the same session while that hash is the same. Failures are never remembered, and without a session snapshot nothing is.
