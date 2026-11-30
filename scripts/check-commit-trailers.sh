#!/usr/bin/env sh
# Checks the AI attribution trailers in one commit message (see AGENTS.md, "Attribution").
# usage: check-commit-trailers.sh <commit-message-file>
# It cannot tell whether AI was used; it only rejects malformed trailers, a second trailer
# for the same agent, and AI or bot co-authors.

awk '
  /^#/ { next }
  {
    line = $0
    sub(/\r$/, "", line)
    l = tolower(line)
    if (l ~ /^(assisted|generated)-by:/) {
      if (line !~ /^(Assisted|Generated)-by: [^:]+:[^ \t]+$/) {
        print "bad trailer: \"" line "\""
        print "  use \"Assisted-by: <agent>:<model>\" or \"Generated-by: <agent>:<model>\", e.g. \"Assisted-by: Claude Code:claude-opus-5-5\""
        bad = 1
      } else {
        agent = line
        sub(/^[^:]+: /, "", agent)
        sub(/:[^:]*$/, "", agent)
        if (agent in seen) {
          print "two trailers for agent \"" agent "\""
          print "  keep one: Generated-by if it wrote essentially all of the commit, otherwise Assisted-by"
          bad = 1
        }
        seen[agent] = 1
      }
    }
    if (l ~ /^co-authored-by:/ && l ~ /<[^>]*(@anthropic\.com|@openai\.com|@cursor\.com|copilot@users\.noreply\.github\.com|\[bot\]@users\.noreply\.github\.com)>/) {
      print "AI listed as co-author: \"" line "\""
      print "  an AI is never Co-authored-by; replace the line with \"Assisted-by: <agent>:<model>\" or \"Generated-by: <agent>:<model>\""
      bad = 1
    }
  }
  END { exit bad }
' "$1"
