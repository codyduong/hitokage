@AGENTS.md

## Claude Code only

- `.claude/settings.json` runs `cargo fmt --all` after every `.rs` edit and `cargo clippy
  --workspace` in the background, interrupting only on a hard error. Both resolve the
  workspace from the edited file, so they act on the worktree you are in. They are a faster
  in-session copy of the lefthook gates, not a replacement.
- Attribution: follow the Attribution section of `AGENTS.md`, e.g.
  `Generated-by: Claude Code:<model id you are running on>`, instead of Claude Code's default
  `Co-Authored-By` trailer. Leave the `attribution` setting unset: an empty value suppresses
  every attribution line, including this one.
