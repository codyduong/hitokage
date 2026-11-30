# Command-correction tool integrations (thefuck / pay-respects)

Short plan, parked for a followup. Goal: when a user runs a hitokagec-style command against
`hitokage` (e.g. `hitokage stop`), correction tools should offer `hitokagec stop` on their
fix keybind. hitokage already prints a git-style suggestion; this makes it machine-consumable.

## Current behavior (already shipped)
`hitokage` rejects stray args via clap and prints to stderr (exit 2):
```
hitokage: 'watch on' is not a hitokage command.
Did you mean `hitokagec watch on`? hitokage takes no commands; use hitokagec for control.
```
The full corrected command is backtick-delimited, so it's trivially extractable.

## 0. Freeze the stderr format as a contract
Both tools key off this text. If we commit to the integrations, treat the two lines as a
stable contract:
- Line 1: `hitokage: '<args>' is not a hitokage command.`  (git-style; recognized phrasing)
- Line 2: `Did you mean \`<full corrected command>\`? ...`  (single backtick-delimited command)

Extraction regex: `` `([^`]+)` `` → yields `hitokagec watch on`. Don't reword without
updating the rules below.

## 1. pay-respects (primary — maintained, native pwsh)
Rule model: TOML with `[[match_err]]` (`pattern` = fast substring first-pass, no regex;
optional) and `suggest` (placeholders incl. `{{err::<regex>}}`). Runtime rule files must be
named after the command, so ship `hitokage.toml`:

```toml
[[match_err]]
pattern = ["is not a hitokage command"]
suggest = ["{{err::Did you mean `(.+?)`}}"]
```
- `_PR_GENERAL.toml` is always parsed (generic tier) and there's an AI fallback module, but a
  command-specific rule is the clean, deterministic path.
- Shell init incl. PowerShell: `pay-respects pwsh --alias [<alias>]` (or `powershell`);
  built-in command-not-found handler (`--nocnf` to disable). Windows-friendly.

## 2. thefuck (best-effort second — pwsh support is shaky)
Per-command Python rule in `~/.config/thefuck/rules/hitokage.py`, roughly:
```python
import re
def match(command):
    return "is not a hitokage command" in command.output
def get_new_command(command):
    m = re.search(r"`([^`]+)`", command.output)
    return m.group(1) if m else []
```
Caveats: thefuck's pwsh support is nominal (`Generic()` / `iex "$(thefuck --alias)"`) with
open issues (#832/#536/#809); PS-native path is a separate fork (PoShFuck). Lower priority
given hitokage is Windows-first.

## 3. Generator subcommand (mirror `completions`)
Emit the rule files from hitokagec, same shape as `hitokagec completions <shell>`:
- `hitokagec integrations pay-respects` → prints `hitokage.toml`
- `hitokagec integrations thefuck`      → prints the Python rule
Users redirect into the tool's rules dir. Keeps the compat layer in-repo and versioned with
the stderr contract it depends on.

## Sequencing
1. Freeze/doc the stderr contract (§0) — cheap, unblocks the rest.
2. `hitokagec integrations pay-respects`.
3. `hitokagec integrations thefuck` (optional).
4. README note on enabling either.

## References
- pay-respects rules: https://github.com/iffse/pay-respects/blob/main/rules.md
- pay-respects README: https://github.com/iffse/pay-respects/blob/main/README.md
- thefuck pwsh issues: https://github.com/nvbn/thefuck/issues/832
- PoShFuck (PS-native fork): https://github.com/mattparkes/PoShFuck
