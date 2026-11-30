#!/usr/bin/env bash
# Checks the AI attribution trailers in one commit message (see AGENTS.md, "Attribution").
# usage: check-commit-trailers.sh <commit-message-file>
# It cannot tell whether AI was used; it only rejects malformed trailers, a second trailer
# for the same tool, and AI or bot co-authors.

set -u

trailer_re='^(Assisted|Generated)-by: ([^:]+):([^[:space:]]+)$'
ai_coauthor_re='<[^>]*(@anthropic\.com|@openai\.com|@cursor\.com|copilot@users\.noreply\.github\.com|\[bot\]@users\.noreply\.github\.com)>'
usage='"Assisted-by: <tool>:<model>" or "Generated-by: <tool>:<model>", where <tool> is the tool that made the edit and <model> the model id it ran, e.g. "Generated-by: Claude Code:claude-opus-5-5"'

declare -A seen=()
bad=0

while IFS= read -r line || [[ -n $line ]]; do
  line=${line%$'\r'}
  [[ $line == '#'* ]] && continue
  lower=${line,,}

  if [[ $lower == assisted-by:* || $lower == generated-by:* ]]; then
    if [[ $line =~ $trailer_re ]]; then
      tool=${BASH_REMATCH[2]}
      if [[ -n ${seen[$tool]-} ]]; then
        echo "two trailers for tool \"$tool\""
        echo "  keep one: Generated-by if it wrote essentially all of the commit, otherwise Assisted-by"
        bad=1
      fi
      seen[$tool]=1
    else
      echo "bad trailer: \"$line\""
      echo "  use $usage"
      bad=1
    fi
  fi

  if [[ $lower == co-authored-by:* && $lower =~ $ai_coauthor_re ]]; then
    echo "AI listed as co-author: \"$line\""
    echo "  an AI is never Co-authored-by; replace the line with $usage"
    bad=1
  fi
done < "$1"

exit "$bad"
